// Shows the meshes that draw::solid makes. Centimetres, y up; the plan's x and y are x and z.
import { floors as finishes, picture } from "./floors.js";
import * as THREE from "./three.js";
import { walker } from "./walk.js";

const { Vector3 } = THREE;
// From where the whole home is seen: high enough to look over full walls.
const PERCH = new Vector3(0.16, 1, 0.42).normalize();

function geometry({ positions, normals, colors, indices }) {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  g.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  g.setIndex(new THREE.BufferAttribute(indices, 1));
  return g;
}

function outline(points, y, down) {
  const shape = new THREE.Shape();
  for (let i = 0; i < points.length; i += 2) shape.lineTo(points[i], -points[i + 1]);
  // `lineTo` starts from the origin.
  shape.curves.shift();
  const g = new THREE.ShapeGeometry(shape);
  g.rotateX(-Math.PI / 2);
  g.translate(0, y, 0);
  if (down) {
    g.index.array.reverse();
    g.attributes.normal.array.forEach((v, i, all) => (all[i] = -v));
  }
  return g;
}

/** The outline of the largest room, preferring ones people live in. */
function largest(rooms) {
  const size = ({ outline: p, finish }) => {
    let area = 0;
    for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) area += p[j] * p[i + 1] - p[i] * p[j + 1];
    return Math.abs(area) * (finish === "wood" ? 2 : 1);
  };
  return rooms.reduce((a, b) => (size(b) > size(a) ? b : a)).outline;
}

export function open(canvas) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  renderer.shadowMap.autoUpdate = false;
  renderer.toneMapping = THREE.NeutralToneMapping;
  renderer.toneMappingExposure = 0.86;

  const scene = new THREE.Scene();
  const soft = new THREE.PMREMGenerator(renderer);
  const surroundings = soft.fromScene(new THREE.RoomEnvironment(), 0.04);
  soft.dispose();
  scene.environment = surroundings.texture;
  scene.environmentIntensity = 0.5;
  const sky = picture(4, 256, (g) => {
    const fade = g.createLinearGradient(0, 0, 0, 256);
    for (const [at, color] of [[0, "#a9cde4"], [0.5, "#dcebf1"], [0.54, "#c3d0c0"], [1, "#b4c4b2"]]) {
      fade.addColorStop(at, color);
    }
    g.fillStyle = fade;
    g.fillRect(0, 0, 4, 256);
  });
  sky.mapping = THREE.EquirectangularReflectionMapping;
  const paper = new THREE.Color("#e8edef");

  const solid = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.85 });
  const glass = new THREE.MeshStandardMaterial({
    vertexColors: true, roughness: 0.05, transparent: true, opacity: 0.24, envMapIntensity: 2.5, depthWrite: false,
  });
  // Seen by lights only, so a wall that is cut away or a missing ceiling still shapes the light.
  const unseen = new THREE.MeshBasicMaterial({ colorWrite: false, depthWrite: false });
  const plaster = new THREE.MeshStandardMaterial({ color: 0xf6f3ec, roughness: 1, emissive: 0xf6f3ec, emissiveIntensity: 0.42 });
  const floors = finishes();

  const sun = new THREE.DirectionalLight(0xffdfae, 2.6);
  const key = new THREE.DirectionalLight(0xf4f7ff, 1.1);
  for (const [light, size, blur] of [[sun, 4096, 1.6], [key, 2048, 6]]) {
    light.castShadow = true;
    light.shadow.mapSize.set(size, size);
    light.shadow.bias = -0.0004;
    light.shadow.normalBias = 1.2;
    light.shadow.radius = blur;
    scene.add(light, light.target);
  }
  scene.add(new THREE.HemisphereLight(0xeaf3fb, 0xcdbb9d, 0.5));

  const camera = new THREE.PerspectiveCamera(38, 1, 10, 9000);
  const orbit = new THREE.OrbitControls(camera, canvas);
  orbit.maxPolarAngle = 1.35;
  orbit.minDistance = 150;
  orbit.maxDistance = 5000;
  orbit.addEventListener("change", draw);

  const [house, furniture, ceiling] = [new THREE.Group(), new THREE.Group(), new THREE.Group()];
  scene.add(house, furniture, ceiling);
  let [walls, rooms, builtIns, placed] = [[], [], [], []];
  let [bounds, top] = [[0, 0, 1, 1], 250];
  let [walking, cutting, angle] = [false, false, 300];
  let frame = 0;
  let above = null;

  const listening = new AbortController();
  const { signal } = listening;
  const obstacles = () => ({ walls, boxes: [...builtIns, ...placed] });
  const walk = walker({ camera, canvas, obstacles, draw, signal });

  const middle = () => new Vector3((bounds[0] + bounds[2]) / 2, 0, (bounds[1] + bounds[3]) / 2);

  function draw() {
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      render();
    });
  }

  function render() {
    const c = middle();
    const [x, z] = [camera.position.x - c.x, camera.position.z - c.z];
    for (const w of walls) {
      const away = !walking && cutting && !w.rail && (!w.outer || w.normal[0] * x + w.normal[1] * z > 0);
      w.low.visible = away;
      w.tall.visible = w.glass.visible = !away;
    }
    for (const m of ceiling.children) m.material = walking ? plaster : unseen;
    scene.background = walking ? sky : paper;
    renderer.render(scene, camera);
  }

  function relight() {
    renderer.shadowMap.needsUpdate = true;
    draw();
  }

  function aim() {
    const c = middle();
    const r = Math.hypot(bounds[2] - bounds[0], bounds[3] - bounds[1]) / 2 + 60;
    const [a, up] = [(angle * Math.PI) / 180, 0.62];
    const from = new Vector3(Math.cos(a) * Math.cos(up), Math.sin(up), Math.sin(a) * Math.cos(up));
    const far = r * 2 + 1000;
    sun.position.copy(c).addScaledVector(from, far);
    key.position.copy(c).addScaledVector(new Vector3(-0.2, 0.93, 0.28).normalize(), far);
    for (const light of [sun, key]) {
      light.target.position.copy(c);
      light.target.updateMatrixWorld();
      Object.assign(light.shadow.camera, { left: -r, right: r, top: r, bottom: -r, near: 100, far: far * 2 });
      light.shadow.camera.updateProjectionMatrix();
    }
    relight();
  }

  /** Backs off until every corner of the home is in view, then centres it. */
  function overview() {
    const c = middle();
    const corners = [bounds[0], bounds[2]].flatMap((x) =>
      [0, top].flatMap((y) => [bounds[1], bounds[3]].map((z) => new Vector3(x, y, z))),
    );
    let far = 2000;
    for (let i = 0; i < 6; i++) {
      camera.position.copy(c).addScaledVector(PERCH, far);
      camera.lookAt(c);
      camera.updateMatrixWorld();
      const seen = corners.map((p) => p.clone().project(camera));
      const [xs, ys] = [seen.map((p) => p.x), seen.map((p) => p.y)];
      const [left, right, low, high] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
      const reach = far * Math.tan((camera.fov * Math.PI) / 360);
      c.addScaledVector(new Vector3().setFromMatrixColumn(camera.matrixWorld, 0), ((left + right) / 2) * reach * camera.aspect);
      c.z -= (((low + high) / 2) * reach) / PERCH.y;
      far *= Math.max(right - left, high - low) / 2 / 0.92;
    }
    orbit.target.copy(c);
    camera.position.copy(c).addScaledVector(PERCH, far);
    orbit.update();
  }

  function clear(group) {
    for (const m of group.children) m.geometry.dispose();
    group.clear();
  }

  function add(group, shape, material, casts) {
    const m = new THREE.Mesh(shape, material);
    m.castShadow = casts;
    m.receiveShadow = material !== unseen;
    group.add(m);
    return m;
  }

  canvas.addEventListener("webglcontextrestored", relight, { signal });

  function resize() {
    const { clientWidth: w, clientHeight: h } = canvas.parentElement;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    // Resizing blanks the canvas until the next frame.
    render();
  }
  const watcher = new ResizeObserver(resize);
  watcher.observe(canvas.parentElement);
  resize();

  return {
    home(home, moved) {
      clear(house);
      clear(ceiling);
      for (const f of home.floors) {
        add(house, outline(f.outline, f.below ? -0.4 : 0), floors[f.finish], false);
        if (!f.roofed) continue;
        const m = add(ceiling, outline(f.outline, home.ceiling, true), unseen, true);
        // Only the sun needs a roof; the soft light from above should reach the furniture.
        m.onBeforeShadow = (_r, _o, _c, eye) => {
          if (eye === key.shadow.camera) m.geometry.setDrawRange(0, 0);
        };
        m.onAfterShadow = () => m.geometry.setDrawRange(0, Infinity);
      }
      walls = home.walls.map((w) => {
        const shape = geometry(w.tall);
        add(house, shape, unseen, true);
        const made = { ...w, tall: add(house, shape, solid, false), low: add(house, geometry(w.low), solid, false) };
        made.glass = add(house, geometry(w.glass), glass, false);
        made.glass.receiveShadow = false;
        return made;
      });
      add(house, geometry(home.fixtures), solid, true);
      rooms = home.floors.filter((f) => f.roofed && !f.below);
      [bounds, top, builtIns] = [home.bounds, home.ceiling, home.boxes];
      aim();
      if (moved) {
        above = null;
        if (walking) this.walk(true);
        else overview();
      }
    },
    pieces(list) {
      clear(furniture);
      placed = list.flatMap((p) => p.boxes);
      for (const p of list) {
        const m = add(furniture, geometry(p.mesh), solid, p.casts);
        m.position.set(p.x, 0, p.z);
        // Plans turn clockwise seen from above, three.js the other way.
        m.rotation.y = (-p.degrees * Math.PI) / 180;
      }
      relight();
    },
    walk(on) {
      if (on && !walking) above = [camera.position.clone(), orbit.target.clone()];
      walking = on;
      orbit.enabled = !on;
      camera.fov = on ? 68 : 38;
      camera.updateProjectionMatrix();
      if (on) {
        walk.start(largest(rooms));
        return;
      }
      walk.stop();
      if (!above) {
        overview();
        return;
      }
      camera.position.copy(above[0]);
      orbit.target.copy(above[1]);
      orbit.update();
      draw();
    },
    cut(on) {
      cutting = on;
      draw();
    },
    sun(degrees) {
      angle = degrees;
      aim();
    },
    paper(color) {
      paper.set(color);
      draw();
    },
    close() {
      listening.abort();
      watcher.disconnect();
      cancelAnimationFrame(frame);
      walk.stop();
      orbit.dispose();
      for (const group of [house, furniture, ceiling]) clear(group);
      for (const m of [solid, glass, unseen, plaster, ...Object.values(floors)]) {
        m.map?.dispose();
        m.dispose();
      }
      sky.dispose();
      surroundings.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
