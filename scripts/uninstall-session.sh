#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/session-paths.sh

if [[ ! -f $marker ]]; then
	echo "Amélie session is not installed."
	exit 0
fi
"${admin[@]}" rm -f -- "$entry" "$dir/amelie-desktop" "$dir/hyprland.lua" "$dir/monitors.py" "$dir/controls.sh" "$dir/osd.css" "$dir/montmartre.png" "$dir/wallpaper" "$dir/amelie-video" "$dir/amelie-still" "$dir/amelie-lock" "$marker"
"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$dir"
echo "Removed the Amélie login session."
