#!/usr/bin/env bash
# Rebuilds crates/web/view3d/three.js, the parts of three.js that the 3D preview uses. Needs npm.
set -euo pipefail
out=$(realpath "$(dirname "$0")/../crates/web/view3d")/three.js
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

cat > entry.js <<'EOF'
export {
  BufferAttribute, BufferGeometry, CanvasTexture, Color, DirectionalLight,
  EquirectangularReflectionMapping, Group, HemisphereLight, Mesh, MeshBasicMaterial,
  MeshStandardMaterial, NeutralToneMapping, PCFShadowMap, PerspectiveCamera, PMREMGenerator,
  RepeatWrapping, Scene, Shape, ShapeGeometry, SRGBColorSpace, Vector2, Vector3,
  WebGLRenderer,
} from "three";
export { OrbitControls } from "three/addons/controls/OrbitControls.js";
export { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
EOF
npm init --yes > /dev/null
npm install --ignore-scripts --silent three@0.188.0 esbuild@0.28.2
npx esbuild entry.js --bundle --minify --format=esm --legal-comments=inline --outfile="$out"
