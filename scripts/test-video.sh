#!/usr/bin/env bash
# Real libmpv, EGL and layer-shell on a virtual output with software GL in CI.
set -euo pipefail
cd "$(dirname "$0")/.."
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
export LIBGL_ALWAYS_SOFTWARE=1
deps=$(readelf -d target/amelie-video)
if grep -Ei 'NEEDED.*lib(gtk|Qt|epoxy)' <<< "$deps"; then
	echo "Unexpected GUI dependency in amelie-video" >&2
	exit 1
fi
tmp=$XDG_RUNTIME_DIR
cleanup() {
	if [[ -f $tmp/protocol ]]; then
		grep -Ec 'wl_surface.*commit' "$tmp/protocol" || :
		tail -22 "$tmp/protocol"
	fi
	if [[ -n ${player:-} ]]; then kill "$player" 2>/dev/null || :; fi
	if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || :; fi
	wait || :
	rm -rf -- "$tmp"
}
trap cleanup EXIT
ffmpeg -v error -f lavfi -i "color=red:s=320x180:r=24,drawbox=color=blue:t=fill:enable='gte(t,0.5)'" -t 1 -c:v libx264 -pix_fmt yuv420p "$tmp/test.mp4"
printf 'xwayland disable\nswaybg_command -\n' > "$tmp/config"
sway -c "$tmp/config" &
server=$!
for i in {1..250}; do
	for socket in "$tmp"/wayland-*; do
		if [[ -S $socket ]]; then export WAYLAND_DISPLAY=${socket##*/}; break 2; fi
	done
	sleep .1
done
: "${WAYLAND_DISPLAY:?No headless output}"
WAYLAND_DEBUG=client target/amelie-video "$tmp/test.mp4" > "$tmp/status" 2>"$tmp/protocol" &
player=$!
for i in {1..250}; do
	kill -0 "$player"
	if grep -q 'hwdec-current=' "$tmp/status"; then break; fi
	sleep .1
done
grep 'hwdec-current=' "$tmp/status"
python3 - <<'PY'
import io, subprocess, time
from PIL import Image
colors = []
end = time.monotonic() + 12
while time.monotonic() < end:
	data = subprocess.check_output(['grim', '-t', 'ppm', '-'])
	im = Image.open(io.BytesIO(data)).convert('RGB')
	r, g, b = im.getpixel((im.width // 2, im.height // 2))
	color = 'red' if r > 180 and max(g, b) < 70 else 'blue' if b > 180 and max(r, g) < 70 else None
	if color and (not colors or colors[-1] != color):
		colors.append(color)
		if len(colors) >= 5:
			break
	time.sleep(.1)
print("Observed frames", colors, "last pixel", (r,g,b))
assert len(colors) >= 5, "Expected two video loops"
PY
kill -0 "$player"
