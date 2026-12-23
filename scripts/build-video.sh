#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --manifest-path session/video/Cargo.toml --release --locked --target-dir target/video
install -m755 target/video/release/amelie-video target/amelie-video
install -m755 target/video/release/amelie-still target/amelie-still
target/amelie-video --check
install -m755 target/video/release/amelie-lock target/amelie-lock
target/amelie-lock --check
