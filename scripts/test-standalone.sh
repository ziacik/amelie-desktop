#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export DESTDIR="$tmp/root"
entry="$DESTDIR/usr/share/wayland-sessions/amelie-standalone.desktop"
bin="$DESTDIR/usr/local/lib/amelie-standalone/amelie-compositor"
fallback="${entry%/*}/amelie.desktop"
mkdir -p "$tmp/target/release" "$tmp/scripts" "$tmp/session" "${entry%/*}"
cp scripts/standalone-session.sh "$tmp/scripts/"
cp session/amelie-standalone.desktop "$tmp/session/"
cp session/amelie.desktop "$fallback"
cp session/amelie.desktop "$tmp/session/"
ln -s "$PWD/target/debug/amelie-compositor" "$tmp/target/release/amelie-compositor"
cp session/amelie-smithay.desktop "$tmp/session/"
ln -s "$PWD/target/debug/amelie-desktop" "$tmp/target/release/amelie-desktop"
cd "$tmp"
run() { ./scripts/standalone-session.sh "$@"; }
echo existing > "$entry"
if run install || run uninstall; then exit 1; fi
grep -qx existing "$entry"
rm "$entry"
ln -s "$fallback" "$entry"
if run install; then exit 1; fi
rm "$entry"
if run install '60 --other'; then exit 1; fi
test ! -e "$entry"
run install
cmp session/amelie-standalone.desktop "$entry"
test -x "$bin"
grep -Fxq 'Exec=/usr/local/lib/amelie-standalone/amelie-compositor --standalone' "$entry"
run install 60
grep -Fxq 'Exec=/usr/local/lib/amelie-standalone/amelie-compositor --standalone --refresh 60' "$entry"
native="${entry%/*}/amelie-smithay.desktop"
dir="$DESTDIR/usr/local/lib/amelie-smithay"
if run install-smithay 60; then exit 1; fi
run install-smithay
cmp session/amelie-smithay.desktop "$native"
test -x "$dir/amelie-desktop"
test -x "$dir/amelie-compositor"
run install-smithay
grep -Fxq 'Exec=/usr/local/lib/amelie-standalone/amelie-compositor --standalone --refresh 60' "$entry"
sed '/^DesktopNames=/d' "$entry" > check.desktop
if command -v desktop-file-validate >/dev/null; then desktop-file-validate check.desktop; fi
# Refuse to take the seat inside a desktop. Never connect to the host seat in a test.
export LIBSEAT_BACKEND=seatd SEATD_SOCK="$tmp/absent" XDG_RUNTIME_DIR="$tmp"
unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
for key in WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY; do
	if env "$key=test" "$bin" --standalone --refresh 60 2> error; then exit 1; fi
	grep -Fq 'GDM' error
done
if WAYLAND_DISPLAY=test "$dir/amelie-compositor" --smithay 2> error; then exit 1; fi
grep -Fq 'GDM' error
run uninstall-smithay
[[ ! -e $dir && ! -e $native && -x $bin ]]
if "$bin" --standalone --refresh 0 2> error; then exit 1; fi
grep -Fq 'Hz' error
run uninstall
run uninstall
[[ ! -e $entry && ! -e ${bin%/*} ]]
cmp session/amelie.desktop "$fallback"
