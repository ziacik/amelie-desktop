#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export DESTDIR="$tmp/root"
menu="$DESTDIR/usr/share/wayland-sessions"
lib="$DESTDIR/usr/local/lib"
entry="$menu/amelie.desktop"
settings="$DESTDIR/usr/local/share/applications/org.amelie.Settings.desktop"
dir="$lib/amelie"
mkdir -p "$tmp/assets" "$tmp/target/release" "$tmp/scripts" "$tmp/session" "$menu"
cp scripts/standalone-session.sh "$tmp/scripts/"
cp session/amelie.desktop session/wallpaper "$tmp/session/"
cp session/org.amelie.Settings.desktop "$tmp/session/"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate session/org.amelie.Settings.desktop; fi
cp -r session/amelie-portals.conf session/portals "$tmp/session/"
portals="$DESTDIR/usr/share/xdg-desktop-portal"
mkdir -p "$portals/portals"
cp assets/montmartre.png "$tmp/assets/"
cp target/amelie-{lock,still,video,polkit} "$tmp/target/"
for file in amelie-compositor amelie-desktop; do
	ln -s "$PWD/target/debug/$file" "$tmp/target/release/$file"
done
cd "$tmp"
run() { ./scripts/standalone-session.sh "$@"; }
echo original > "$menu/gnome.desktop"
echo existing > "$entry"
if run install || run uninstall; then exit 1; fi
grep -qx existing "$entry"
rm "$entry"
ln -s "$menu/gnome.desktop" "$entry"
if run install; then exit 1; fi
rm "$entry"
if run install 60; then exit 1; fi
echo unrelated > "$portals/gnome-portals.conf"
ln -s "$portals/gnome-portals.conf" "$portals/amelie-portals.conf"
if run install || run uninstall; then exit 1; fi
rm "$portals/amelie-portals.conf"

# Upgrade the original panel and terminal registrations in a private staging tree.
previous="$lib/amelie-smithay"
trial="$lib/amelie-standalone"
retired="$lib/amelie-desktop"
mkdir -p "$previous" "$trial" "$retired"
touch "$previous/.amelie-smithay-v1" "$retired/.amelie-session-v1" "$retired/controls.sh"
touch "$trial/amelie-compositor" "$retired/keep"
echo 'Exec=/usr/local/lib/amelie-smithay/amelie-compositor --smithay' > "$menu/amelie-smithay.desktop"
echo 'Exec=/usr/local/lib/amelie-standalone/amelie-compositor --standalone --refresh 60' > "$menu/amelie-standalone.desktop"
if run install; then exit 1; fi
test -f "$menu/amelie-smithay.desktop"
test ! -e "$dir"
touch "$trial/.amelie-standalone-v1"
run install
cmp session/org.amelie.Settings.desktop "$settings"
echo custom >> "$settings"
if run install || run uninstall; then exit 1; fi
grep -qx custom "$settings"
cp session/org.amelie.Settings.desktop "$settings"
cmp session/amelie-portals.conf "$portals/amelie-portals.conf"
cmp session/portals/amelie.portal "$portals/portals/amelie.portal"
echo custom >> "$portals/portals/amelie.portal"
if run install || run uninstall; then exit 1; fi
grep -qx custom "$portals/portals/amelie.portal"
cp session/portals/amelie.portal "$portals/portals/amelie.portal"
test ! -e "$trial"
test ! -e "$previous"
test ! -e "$retired/controls.sh"
test -f "$retired/keep"
test ! -e "$menu/amelie-standalone.desktop"
test ! -e "$menu/amelie-smithay.desktop"
# Upgrade only an exact, marked registration from before lock support.
sed -i '/^Comment=/s/$/ Zamykanie obrazovky nie je k dispozícii./' "$entry"
cp "$entry" "$tmp/old.desktop"
echo '# local edit' >> "$entry"
if run install || run uninstall; then exit 1; fi
grep -Fxq '# local edit' "$entry"
cp "$tmp/old.desktop" "$entry"
run install
cmp session/amelie.desktop "$entry"
if grep -Fq 'nie je k dispozícii' "$entry"; then exit 1; fi
grep -Fxq 'Name=Amélie' "$entry"
grep -Fxq 'Exec=/usr/local/lib/amelie/amelie-compositor --desktop' "$entry"
test -x "$dir/amelie-desktop"
test -x "$dir/amelie-compositor"
for file in wallpaper amelie-polkit amelie-lock amelie-video amelie-still; do test -x "$dir/$file"; done
cmp assets/montmartre.png "$dir/montmartre.png"
test "$retired/amelie-video" -ef "$dir/amelie-video"
"$retired/amelie-video" --check
sed '/^DesktopNames=/d' "$entry" > check.desktop
if command -v desktop-file-validate >/dev/null; then desktop-file-validate check.desktop; fi

# Refuse to take the seat inside a desktop. Never connect to the host seat in a test.
export LIBSEAT_BACKEND=seatd SEATD_SOCK="$tmp/absent" XDG_RUNTIME_DIR="$tmp"
unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
for key in WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY; do
	for mode in --desktop --standalone; do
		if env "$key=test" "$dir/amelie-compositor" "$mode" 2> error; then exit 1; fi
		grep -Fq 'GDM' error
	done
done
if "$dir/amelie-compositor" --standalone --refresh 0 2> error; then exit 1; fi
grep -Fq 'Hz' error
run uninstall
run uninstall
[[ ! -e $dir && ! -e $entry && ! -e $settings && ! -L $retired/amelie-video ]]
[[ ! -e $portals/amelie-portals.conf && ! -e $portals/portals/amelie.portal ]]
grep -qx unrelated "$portals/gnome-portals.conf"
test -f "$retired/keep"
# Never take over an unrelated installation at the compatibility path.
touch "$retired/amelie-video"
if run install; then exit 1; fi
test -f "$retired/amelie-video"
rm "$retired/amelie-video"
# Retry an interruption immediately after moving the running session.
mkdir "$dir"
touch "$dir/.amelie-smithay-v1"
echo 'Exec=/usr/local/lib/amelie-smithay/amelie-compositor --smithay' > "$menu/amelie-smithay.desktop"
run install
test ! -e "$menu/amelie-smithay.desktop"
test ! -e "$dir/.amelie-smithay-v1"
run uninstall
run install
run uninstall
grep -qx original "$menu/gnome.desktop"
