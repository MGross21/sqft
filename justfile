default:
    @just --list

# Open the app on this computer
dev: models
    cd crates/web && trunk serve --cargo-profile local --open

# Build the site into crates/web/dist
build: models
    cd crates/web && trunk build --release
    scripts/threads.sh

# Download the models that read plans and photos
models:
    scripts/models.sh

check $CARGO_BUILD_WARNINGS="deny":
    cargo fmt --check
    cargo clippy -p sqft-engine --all-targets
    cargo clippy -p sqft-web --target wasm32-unknown-unknown
    cargo test -p sqft-engine --release
    cargo test -p sqft-web --lib
