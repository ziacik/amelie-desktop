#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
dest="${PREFIX:-$HOME/.local}/bin"
install -Dm755 target/release/amelie-desktop "$dest/amelie-desktop"
printf 'Installed %s/amelie-desktop\n' "$dest"
