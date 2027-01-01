#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --manifest-path session/video/Cargo.toml --check
cargo clippy --manifest-path session/video/Cargo.toml --locked --target-dir target/video --all-targets -- -D warnings
cargo test --manifest-path session/video/Cargo.toml --locked --target-dir target/video
./scripts/build-video.sh
./scripts/build-polkit.sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
target/debug/amelie-desktop snapshot target/preview.png
target/debug/amelie-desktop gallery-snapshots target/gallery
repeat=$(mktemp -d)
trap 'rm -rf -- "$repeat"' EXIT
mkdir "$repeat/empty"
printf '<fontconfig><dir>%s/empty</dir><cachedir>%s/cache</cachedir></fontconfig>\n' "$repeat" "$repeat" > "$repeat/fonts.conf"
FONTCONFIG_FILE="$repeat/fonts.conf" XDG_DATA_DIRS="$repeat/empty" TZ=Pacific/Honolulu AMELIE_REDUCED_MOTION=1 \
	target/debug/amelie-desktop gallery-snapshots "$repeat"
for name in {focus,gallery,controls,invalid,dialog,home,small,catalog,pins-full,pins-empty,results,windows,windows-small,attached,share,answer,follow-up,plan,partial,panel,suspend,suspend-small,lock-error,cast,cast-stop,notification,notification-actions,authorize,authorize-input,settings,settings-small,settings-offline,network,network-password,network-small,bluetooth,bluetooth-small,bluetooth-code,bluetooth-code-small,projection,projection-review,projection-small,projection-live,projection-search,projection-empty,power,power-small,power-offline,power-denied}-{1,2}x.png; do
	cmp "target/gallery/$name" "$repeat/$name"
done
bash scripts/test-portal-runtime.sh
./scripts/test-wallpaper.sh session/wallpaper
cargo clippy --locked -p amelie-compositor --features standalone --all-targets -- -D warnings
cargo test --locked -p amelie-compositor --features standalone
cargo build --locked -p amelie-compositor --features standalone
./scripts/test-standalone.sh
./scripts/test-polkit.sh
