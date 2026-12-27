#!/usr/bin/env bash
# Adds the multi-threaded vision worker to a finished build: threads.sh [DIST]
set -euo pipefail
dist=$(realpath "${1:-$(dirname "$0")/../crates/web/dist}")
cd "$(dirname "$0")/../crates/web"

flags="-C target-feature=+simd128,+atomics,+bulk-memory,+mutable-globals"
for arg in shared-memory import-memory max-memory=536870912 \
  export=__wasm_init_tls export=__tls_size export=__tls_align export=__tls_base; do
  flags+=" -C link-arg=--$arg"
done

# Threads need a standard library built with atomics, which is still an unstable cargo feature.
export RUSTC_BOOTSTRAP=1 CARGO_UNSTABLE_BUILD_STD=std,panic_abort RUSTFLAGS=$flags
trunk build --release --locked --filehash false --dist "$dist/threads" threads.html
rm "$dist/threads/index.html"
