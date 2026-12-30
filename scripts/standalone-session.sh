#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# != 1 )) || [[ $1 != install && $1 != uninstall ]]; then
	echo "Použitie: $0 install | uninstall" >&2
	exit 2
fi
root=${DESTDIR:-}
admin=()
if [[ -n $root ]]; then
	[[ $root == /* && -d $root && ! $root -ef / ]] || {
		echo "DESTDIR musí byť samostatný absolútny adresár." >&2
		exit 1
	}
elif (( EUID == 0 )); then
	echo "Skript spustite ako bežný používateľ." >&2
	exit 1
else
	admin=(sudo)
fi

lib="$root/usr/local/lib"
menu="$root/usr/share/wayland-sessions"
dir="$lib/amelie"
marker="$dir/.amelie-v1"
entry="$menu/amelie.desktop"
settings="$root/usr/local/share/applications/org.amelie.Settings.desktop"
portals="$root/usr/share/xdg-desktop-portal"
portal_files=(amelie-portals.conf portals/amelie.portal)
retired="$lib/amelie-desktop"
# ai-wallpaper probes this exact executable before it saves an animated selection.
probe="$retired/amelie-video"
target=../amelie/amelie-video
helpers=(wallpaper amelie-polkit amelie-lock amelie-video amelie-still montmartre.png)

refuse() {
	echo "Cieľ nepatrí inštalátoru Amélie alebo bol upravený: $1" >&2
	exit 1
}

check_dir() {
	local path=$1 owner=$2 file
	[[ ! -L $path && ! -L $owner ]] || refuse "$path"
	[[ ! -e $path || -f $owner ]] || refuse "$path"
	for file in "$path/amelie-compositor" "$path/amelie-desktop" "${helpers[@]/#/$path/}"; do
		[[ ! -L $file && ( ! -e $file || -f $file ) ]] || refuse "$file"
	done
}

known_entry() {
	# The original single-session registration predated the screen lock.
	local previous_entry=ba1ffd477f549a7ce84520e15474a6daa2cbd5ef22a1ab792b55876a65fbff2d
	cmp -s session/amelie.desktop "$entry" || [[ $(sha256sum < "$entry") == "$previous_entry  -" ]]
}

[[ ! -L $retired && ( ! -e $retired || -d $retired ) ]] || refuse "$retired"
if [[ -L $probe ]]; then
	[[ -f $marker && $(readlink "$probe") == "$target" ]] || refuse "$probe"
elif [[ -e $probe && ! -f $retired/.amelie-session-v1 ]]; then
	refuse "$probe"
fi
[[ ! -L $entry && ( ! -e $entry || -f $entry ) ]] || refuse "$entry"
[[ ! -L $settings && ! -L ${settings%/*} ]] || refuse "$settings"
if [[ -e $settings ]]; then
	[[ -f $marker && -f $settings ]] && cmp -s session/org.amelie.Settings.desktop "$settings" || refuse "$settings"
fi
for path in "$portals" "$portals/portals"; do
	[[ ! -L $path && ( ! -e $path || -d $path ) ]] || refuse "$path"
done
for file in "${portal_files[@]}"; do
	path="$portals/$file"
	[[ ! -L $path ]] || refuse "$path"
	if [[ -e $path ]]; then
		[[ -f $marker && -f $path ]] && cmp -s "session/$file" "$path" || refuse "$path"
	fi
done
if [[ $1 == uninstall ]]; then
	check_dir "$dir" "$marker"
	if [[ -e $entry ]]; then
		[[ -f $marker ]] && known_entry || refuse "$entry"
	fi
	[[ -f $marker ]] || exit 0
	"${admin[@]}" rm -f -- "$settings"
	"${admin[@]}" rm -f -- "${portal_files[@]/#/$portals/}"
	if [[ -L $probe ]]; then
		"${admin[@]}" rm -- "$probe"
		"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$retired"
	fi
	"${admin[@]}" rm -f -- "${helpers[@]/#/$dir/}" "$entry" "$dir/amelie-compositor" "$dir/amelie-desktop" "$marker"
	"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$dir"
	exit 0
fi

# Check all obsolete installations before changing any of them.
previous="$lib/amelie-smithay"
trial="$lib/amelie-standalone"
# Keep the old marker until both registrations have been retired. A retry
# after the directory rename must still recognize the installation.
panel_marker="$previous/.amelie-smithay-v1"
if [[ -f $dir/.amelie-smithay-v1 ]]; then
	panel_marker="$dir/.amelie-smithay-v1"
	check_dir "$dir" "$panel_marker"
else
	check_dir "$dir" "$marker"
fi
check_dir "$previous" "$previous/.amelie-smithay-v1"
if [[ -d $previous ]]; then
	[[ ! -e $dir && ! -e $previous/.amelie-v1 && ! -L $previous/.amelie-v1 ]] || refuse "$dir"
fi
[[ ! -L $marker ]] || refuse "$marker"
[[ ! -e $trial/.amelie-standalone-v1 ]] || check_dir "$trial" "$trial/.amelie-standalone-v1"
[[ ! -e $retired/.amelie-session-v1 ]] || check_dir "$retired" "$retired/.amelie-session-v1"
check_old_entry() {
	local path=$1 owner=$2 command=$3
	[[ ! -L $path ]] || refuse "$path"
	[[ -e $path ]] || return 0
	[[ -f $path && -f $owner ]] && grep -Eq "^Exec=$command$" "$path" || refuse "$path"
}
check_old_entry "$menu/amelie-smithay.desktop" "$panel_marker" \
	'/usr/local/lib/amelie-smithay/amelie-compositor --smithay'
check_old_entry "$menu/amelie-standalone.desktop" "$trial/.amelie-standalone-v1" \
	'/usr/local/lib/amelie-standalone/amelie-compositor --standalone( --refresh [0-9]+)?'
if [[ -e $entry ]]; then
	if known_entry; then
		[[ -f $marker ]] || refuse "$entry"
	else
		# Only replace the exact v1 desktop file that originally held this ID.
		v1=1a301535c9b0b32a6d4e294ff898cd0a5a4b49ddd0077b46cb795236a30f604b
		[[ -f $retired/.amelie-session-v1 && $(sha256sum < "$entry") == "$v1  -" ]] || refuse "$entry"
	fi
fi

if [[ -z $root ]]; then
	test -x /usr/bin/gio || { echo "Chýba /usr/bin/gio." >&2; exit 1; }
	command -v jq >/dev/null || { echo "Chýba jq." >&2; exit 1; }
	./scripts/build-video.sh
	./scripts/build-polkit.sh
	cargo build --locked --release --target-dir target -p amelie-compositor -p amelie-desktop --features amelie-compositor/standalone
fi
test -x target/release/amelie-compositor
test -x target/release/amelie-desktop
test -x target/amelie-video
test -x target/amelie-still
test -x target/amelie-lock
test -x target/amelie-polkit
test -x session/wallpaper
test -r assets/montmartre.png

# Rename the running compositor's directory so it can still find its sibling shell.
if [[ -d $previous ]]; then
	"${admin[@]}" mv -T -- "$previous" "$dir"
fi
"${admin[@]}" install -Dm644 /dev/null "$marker"
"${admin[@]}" install -m755 target/release/amelie-compositor target/release/amelie-desktop "$dir/"
"${admin[@]}" install -m755 session/wallpaper target/amelie-polkit target/amelie-lock target/amelie-video target/amelie-still "$dir/"
"${admin[@]}" install -m644 assets/montmartre.png "$dir/"
"${admin[@]}" install -Dm644 session/amelie.desktop "$entry"
"${admin[@]}" install -Dm644 session/org.amelie.Settings.desktop "$settings"
for file in "${portal_files[@]}"; do
	"${admin[@]}" install -Dm644 "session/$file" "$portals/$file"
done
"${admin[@]}" rm -f -- "$menu/amelie-smithay.desktop" "$menu/amelie-standalone.desktop" "$dir/.amelie-smithay-v1"
if [[ -f $trial/.amelie-standalone-v1 ]]; then
	"${admin[@]}" rm -f -- "$trial"/{amelie-compositor,.amelie-standalone-v1}
	"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$trial"
fi
if [[ -f $retired/.amelie-session-v1 ]]; then
	"${admin[@]}" rm -f -- "$retired"/{amelie-desktop,amelie-lock,amelie-still,amelie-video,controls.sh,hyprland.lua,monitors.py,montmartre.png,wallpaper,.amelie-session-v1}
	"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$retired"
fi
if [[ ! -L $probe ]]; then
	"${admin[@]}" mkdir -p -- "$retired"
	"${admin[@]}" ln -sT -- "$target" "$probe"
fi
printf 'Relácia Amélie je pripravená v %s\n' "$entry"
