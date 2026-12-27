#!/usr/bin/env bash
# Downloads the third-party models into /models.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p models

fetch() {
  local name=$1 sha=$2 url=$3
  if echo "$sha  models/$name" | sha256sum --check --status 2>/dev/null; then
    echo "$name is up to date"
    return
  fi
  echo "Downloading $name"
  curl --fail --silent --show-error --location --retry 3 --output "models/$name.part" "$url"
  echo "$sha  models/$name.part" | sha256sum --check --quiet
  mv -f "models/$name.part" "models/$name"
}

hub=https://huggingface.co

fetch furniture.onnx 0acee6c44082a997bb3b7a70709bcba893e63f9f8337e9a02d0345a7c0e88c1e \
  "$hub/onnx-community/dfine_s_obj365-ONNX/resolve/a61e4cdfe4f9d3188a305d91e37dbf38688ffbb8/onnx/model_fp16.onnx"
fetch text-recognition.rten 606d9a0414c6b73c99df75b707c11c70d1c8b12e1d4f900922e185fc37bfca65 \
  "$hub/robertknight/ocrs/resolve/df0edd170279ab971b53e094c627255a87e1a503/text-rec-checkpoint-s52qdbqt.rten"
