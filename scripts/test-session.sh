#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export DESTDIR="$tmp/root"
entry="$DESTDIR/usr/share/wayland-sessions/amelie.desktop"
dir="$DESTDIR/usr/local/lib/amelie-desktop"
mkdir -p "$tmp/target/release" "$(dirname "$entry")"
cp -r scripts assets session "$tmp/"
ln -s "$PWD/target/debug/amelie-desktop" "$tmp/target/release/amelie-desktop"
ln -s "$PWD/target/amelie-video" "$tmp/target/amelie-video"
ln -s "$PWD/target/amelie-still" "$tmp/target/amelie-still"
ln -s "$PWD/target/amelie-lock" "$tmp/target/amelie-lock"
cd "$tmp"
echo existing > "$entry"
if ./scripts/install-session.sh || ./scripts/uninstall-session.sh; then exit 1; fi
grep -qx existing "$entry"
rm "$entry"
echo original > "$(dirname "$entry")/gnome.desktop"
./scripts/install-session.sh
ln "$dir/hyprland.lua" "$tmp/original.lua"
./scripts/install-session.sh
[[ "$tmp/original.lua" -ef "$dir/hyprland.lua" ]]
echo '-- outdated' > "$dir/hyprland.lua"
./scripts/install-session.sh
[[ ! "$tmp/original.lua" -ef "$dir/hyprland.lua" ]]
"$dir/amelie-desktop" --help
"$dir/amelie-lock" --check
cmp "$dir/montmartre.png" assets/montmartre.png
test -x "$dir/amelie-still"
./scripts/test-wallpaper.sh "$dir/wallpaper"
cmp "$dir/hyprland.lua" session/hyprland.lua
bash scripts/test-controls.sh "$dir/controls.sh"
cmp "$dir/monitors.py" session/monitors.py
python3 -B scripts/test-monitors.py "$dir/monitors.py"
if command -v lua >/dev/null; then lua scripts/test-bindings.lua "$dir/hyprland.lua"; fi
cmp "$entry" session/amelie.desktop
grep -Fxq 'Exec=/usr/bin/start-hyprland -- --config /usr/local/lib/amelie-desktop/hyprland.lua' "$entry"
grep -Fxq 'DesktopNames=Amelie;Hyprland;' "$entry"
# DesktopNames is a display-manager extension outside the application spec.
sed '/^DesktopNames=/d' "$entry" > check.desktop
if command -v desktop-file-validate >/dev/null; then desktop-file-validate check.desktop; fi
if command -v luac >/dev/null; then luac -p "$dir/hyprland.lua"; fi
./scripts/uninstall-session.sh
./scripts/uninstall-session.sh
[[ ! -e $dir && ! -e $entry ]]
grep -qx original "$(dirname "$entry")/gnome.desktop"
