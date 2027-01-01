import { Vector3 } from "./three.js";

const EYE = 160;
const BODY = 16;
const PACE = 170;
const KEYS = {
  KeyW: "up", KeyS: "down", KeyA: "left", KeyD: "right",
  ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
};

function toSegment(x, z, [ax, az, bx, bz]) {
  const [dx, dz] = [bx - ax, bz - az];
  const t = ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz || 1);
  const k = Math.max(0, Math.min(1, t));
  return Math.hypot(x - ax - dx * k, z - az - dz * k);
}

function inside(outline, x, z) {
  let odd = false;
  for (let i = 0, j = outline.length - 2; i < outline.length; j = i, i += 2) {
    const [ax, az, bx, bz] = [outline[i], outline[i + 1], outline[j], outline[j + 1]];
    if (az > z !== bz > z && x < ((bx - ax) * (z - az)) / (bz - az) + ax) odd = !odd;
  }
  return odd;
}

/** First-person movement. `obstacles()` gives `{ walls, boxes }`; `draw` asks for a new frame. */
export function walker({ camera, canvas, obstacles, draw, signal }) {
  const held = new Set();
  let [on, stepping, last] = [false, false, 0];
  let [yaw, pitch] = [0, 0];
  let [goal, tap] = [null, null];

  function blocked(x, z) {
    const { walls, boxes } = obstacles();
    return (
      walls.some((w) => w.stops.some((s) => toSegment(x, z, s) < w.thickness / 2 + BODY)) ||
      boxes.some(([ax, az, bx, bz]) => x > ax - BODY && x < bx + BODY && z > az - BODY && z < bz + BODY)
    );
  }

  /** The free spot furthest from the room's middle, with floor ahead when looking there. */
  function entrance(outline) {
    const xs = outline.filter((_, i) => i % 2 === 0);
    const zs = outline.filter((_, i) => i % 2 === 1);
    const [x0, x1, z0, z1] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)];
    const [cx, cz] = [(x0 + x1) / 2, (z0 + z1) / 2];
    let best = { x: cx, z: cz, yaw: 0, worth: -1 };
    for (let x = x0; x < x1; x += 20) {
      for (let z = z0; z < z1; z += 20) {
        const far = Math.hypot(x - cx, z - cz) || 1;
        const clear = [0, 30, 60, 90].findIndex((d) => blocked(x - ((x - cx) / far) * d, z - ((z - cz) / far) * d));
        const worth = far + (clear < 0 ? 4 : clear) * 1000;
        if (clear !== 0 && worth > best.worth && inside(outline, x, z)) {
          best = { x, z, yaw: Math.atan2(x - cx, z - cz), worth };
        }
      }
    }
    return best;
  }

  function look() {
    camera.rotation.set(pitch, yaw, 0, "YXZ");
    draw();
  }

  function go() {
    if (stepping || !(held.size || goal)) return;
    stepping = true;
    last = performance.now();
    requestAnimationFrame(step);
  }

  function step(now) {
    stepping = false;
    if (!on) return;
    const reach = (PACE * Math.min(50, Math.max(0, now - last))) / 1000;
    last = now;
    const { position } = camera;
    const { x, z } = position;
    const ahead = held.has("up") - held.has("down");
    const right = held.has("right") - held.has("left");
    let [dx, dz] = [Math.cos(yaw) * right - Math.sin(yaw) * ahead, -Math.cos(yaw) * ahead - Math.sin(yaw) * right];
    if (held.size) goal = null;
    else if (goal) [dx, dz] = [goal.x - x, goal.z - z];
    const long = Math.hypot(dx, dz);
    if (goal && long < reach + 1) goal = null;
    if (long > 0) {
      const [mx, mz] = [(dx / long) * reach, (dz / long) * reach];
      // A new layout can put a piece where someone stands; let them out.
      const stuck = blocked(x, z);
      if (stuck || !blocked(x + mx, z)) position.x += mx;
      if (stuck || !blocked(position.x, z + mz)) position.z += mz;
      if (Math.hypot(position.x - x, position.z - z) < reach * 0.2) goal = null;
      draw();
    }
    if (held.size || goal) {
      stepping = true;
      requestAnimationFrame(step);
    }
  }

  function press(e) {
    const way = KEYS[e.code];
    if (!on || !way || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target.closest?.("input, select, dialog")) return;
    e.preventDefault();
    // The page would otherwise flip to the next layout.
    e.stopImmediatePropagation();
    held.add(way);
    go();
  }

  function drag(e) {
    if (tap?.id !== e.pointerId) return;
    const [dx, dy] = [e.clientX - tap.x, e.clientY - tap.y];
    tap = { ...tap, x: e.clientX, y: e.clientY, moved: tap.moved + Math.abs(dx) + Math.abs(dy) };
    yaw += dx * 0.004;
    pitch = Math.max(-1.2, Math.min(1.2, pitch + dy * 0.004));
    look();
  }

  function release(e) {
    const quick = tap?.id === e.pointerId && tap.moved < 8;
    tap = null;
    if (!quick) return;
    const r = canvas.getBoundingClientRect();
    const [u, v] = [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
    const ray = new Vector3(u * 2 - 1, 1 - v * 2, 0.5).unproject(camera).sub(camera.position);
    if (ray.y > -1e-3) return;
    goal = camera.position.clone().addScaledVector(ray, -EYE / ray.y);
    go();
  }

  addEventListener("keydown", press, { capture: true, signal });
  addEventListener("keyup", (e) => held.delete(KEYS[e.code]), { signal });
  addEventListener("blur", () => held.clear(), { signal });
  canvas.addEventListener("pointerdown", (e) => {
    if (!on) return;
    canvas.setPointerCapture(e.pointerId);
    tap = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: 0 };
  }, { signal });
  canvas.addEventListener("pointermove", drag, { signal });
  canvas.addEventListener("pointerup", release, { signal });
  canvas.addEventListener("pointercancel", () => (tap = null), { signal });

  return {
    start(outline) {
      on = true;
      const from = entrance(outline);
      camera.position.set(from.x, EYE, from.z);
      [yaw, pitch] = [from.yaw, -0.16];
      look();
    },
    stop() {
      on = false;
      held.clear();
      [goal, tap] = [null, null];
    },
  };
}
