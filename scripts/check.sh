#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --manifest-path session/video/Cargo.toml --check
cargo clippy --manifest-path session/video/Cargo.toml --locked --target-dir target/video --all-targets -- -D warnings
cargo test --manifest-path session/video/Cargo.toml --locked --target-dir target/video
./scripts/build-video.sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
target/debug/amelie-desktop snapshot target/preview.png
./scripts/test-wallpaper.sh session/wallpaper
cargo clippy --locked -p amelie-compositor --features standalone --all-targets -- -D warnings
cargo test --locked -p amelie-compositor --features standalone
cargo build --locked -p amelie-compositor --features standalone
./scripts/test-standalone.sh
