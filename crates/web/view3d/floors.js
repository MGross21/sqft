import * as THREE from "./three.js";

export function picture(width, height, draw) {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [width, height];
  draw(canvas.getContext("2d"));
  const t = new THREE.CanvasTexture(canvas);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

// `side` is the size in centimetres that one copy of the picture covers.
function tiled(side, draw) {
  const t = picture(512, 512, (g) => {
    g.scale(512 / side, 512 / side);
    draw((color, ...box) => {
      g.fillStyle = color;
      g.fillRect(...box);
    }, side);
  });
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.repeat.set(1 / side, 1 / side);
  t.anisotropy = 8;
  return t;
}

const planks = (tones, width, seam) => (fill, side) => {
  for (let n = 0; n * width < side; n++) {
    const [x, joint] = [n * width, (n * 97) % side];
    fill(tones[n % tones.length], x, 0, width, joint);
    fill(tones[(n + 2) % tones.length], x, joint, width, side - joint);
    fill(seam, x, 0, 0.7, side);
    for (const y of [0, joint]) fill(seam, x, y, width, 0.7);
  }
};
const tiles = (color, seam, step) => (fill, side) => {
  fill(color, 0, 0, side, side);
  for (let i = 0; i < side; i += step) {
    fill(seam, i, 0, 0.8, side);
    fill(seam, 0, i, side, 0.8);
  }
};
const specks = (color, dots) => (fill, side) => {
  fill(color, 0, 0, side, side);
  for (let i = 0; i < 9000; i++) {
    fill(dots[i % dots.length], Math.random() * side, Math.random() * side, 0.5, 0.5);
  }
};
const FINISHES = {
  wood: [256, planks(["#d9bd92", "#cfb084", "#e0c69e", "#d4b78b"], 16, "#a98a60")],
  carpet: [128, specks("#ddd6ca", ["#cfc6b8", "#e8e3da", "#d5ccbf"])],
  tile: [120, tiles("#e3e8e6", "#bcc7c6", 30)],
  mosaic: [80, tiles("#d5e4e7", "#adc3c8", 10)],
  deck: [120, planks(["#b9b3a2", "#aea894", "#c1bba9"], 12, "#7d7868")],
  plain: [128, specks("#e6e0d4", ["#dcd5c7", "#efeae0"])],
};

export const floors = () =>
  Object.fromEntries(
    Object.entries(FINISHES).map(([name, [side, draw]]) => {
      const roughness = name === "wood" ? 0.55 : 0.9;
      return [name, new THREE.MeshStandardMaterial({ map: tiled(side, draw), roughness })];
    }),
  );
