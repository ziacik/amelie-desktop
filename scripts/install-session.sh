#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/session-paths.sh

if [[ -z $root ]]; then
	if (( EUID == 0 )); then
		echo "Run this script as your regular user. It calls sudo after building." >&2
		exit 1
	fi
	if [[ ! -r /etc/pam.d/system-auth && ! -r /usr/lib/pam.d/system-auth ]]; then echo "Missing system-auth PAM configuration" >&2; exit 1; fi
	for program in start-hyprland Hyprland python3 hyprctl jq foot hyprshutdown systemctl gio brightnessctl wpctl playerctl grim slurp wl-copy rfkill; do
		if [[ ! -x /usr/bin/$program ]]; then
			echo "Missing /usr/bin/$program. Install the Manjaro dependencies in README.md." >&2
			exit 1
		fi
	done
	if command -v pacman >/dev/null && package=$(pacman -Q hyprland 2>/dev/null); then
		version=${package#* }
		if [[ $(vercmp "${version#*:}" 0.55.0) == -1 ]]; then
			echo "Amélie requires Hyprland 0.55 or newer with Lua support." >&2
			exit 1
		fi
	fi
	./scripts/build-video.sh
	cargo build --locked --release --target-dir target
fi
test -x target/release/amelie-desktop
target/amelie-video --check
target/amelie-lock --check
"${admin[@]}" install -Dm644 /dev/null "$marker"
"${admin[@]}" install -m755 target/release/amelie-desktop "$dir/amelie-desktop"
"${admin[@]}" install -m755 target/amelie-video "$dir/amelie-video"
"${admin[@]}" install -m755 target/amelie-still "$dir/amelie-still"
"${admin[@]}" install -m755 target/amelie-lock "$dir/amelie-lock"
"${admin[@]}" install -m755 session/wallpaper "$dir/wallpaper"
"${admin[@]}" install -m644 session/monitors.py session/controls.sh assets/montmartre.png "$dir/"
"${admin[@]}" rm -f -- "$dir/osd.css"
# Hyprland watches this path during upgrades. Never unlink the live config.
if ! cmp -s session/hyprland.lua "$dir/hyprland.lua"; then
	config_tmp=$("${admin[@]}" mktemp "$dir/.hyprland.lua.XXXXXXXX")
	trap '"${admin[@]}" rm -f -- "$config_tmp"' EXIT
	"${admin[@]}" install -m644 session/hyprland.lua "$config_tmp"
	"${admin[@]}" mv -fT -- "$config_tmp" "$dir/hyprland.lua"
	trap - EXIT
fi
# Publish the login option only once all its dependencies are installed.
"${admin[@]}" install -Dm644 session/amelie.desktop "$entry"
printf 'Installed Amélie Desktop at %s\n' "$entry"
