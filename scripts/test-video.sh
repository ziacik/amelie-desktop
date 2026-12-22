#!/usr/bin/env bash
# Real libmpv, GTK and layer-shell on a virtual output with software GL in CI.
set -euo pipefail
cd "$(dirname "$0")/.."
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland
tmp=$XDG_RUNTIME_DIR
cleanup() {
	if [[ -n ${player:-} ]]; then kill "$player" 2>/dev/null || :; fi
	if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || :; fi
	wait || :
	rm -rf -- "$tmp"
}
trap cleanup EXIT
ffmpeg -v error -f lavfi -i color=red:s=320x180:r=24 -t 1 -c:v libx264 -pix_fmt yuv420p "$tmp/test.mp4"
echo 'output * bg #000000 solid_color' > "$tmp/config"
sway -c "$tmp/config" &
server=$!
for i in {1..100}; do
	for socket in "$tmp"/wayland-*; do
		if [[ -S $socket ]]; then export WAYLAND_DISPLAY=${socket##*/}; break 2; fi
	done
	sleep .1
done
: "${WAYLAND_DISPLAY:?No headless output}"
target/amelie-video "$tmp/test.mp4" > "$tmp/status" &
player=$!
for i in {1..100}; do
	kill -0 "$player"
	if grep -q 'hwdec-current=' "$tmp/status"; then break; fi
	sleep .1
done
grep 'hwdec-current=' "$tmp/status"
sleep 2
kill -0 "$player"
grim "$tmp/shot.png"
python3 - "$tmp/shot.png" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert('RGB')
r,g,b = im.getpixel((im.width//2, im.height//2))
assert r > 180 and max(g,b) < 70, (r,g,b)
PY
