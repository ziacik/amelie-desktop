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
	for pid in "${still:-}" "${locker:-}" "${keyboard:-}"; do if [[ -n $pid ]]; then kill "$pid" 2>/dev/null || :; fi; done
	if [[ -n ${player:-} ]]; then kill "$player" 2>/dev/null || :; fi
	if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || :; fi
	wait || :
	rm -rf -- "$tmp"
}
trap cleanup EXIT
ffmpeg -v error -f lavfi -i "color=red:s=320x180:r=24,drawbox=color=blue:t=fill:enable='gte(t,0.5)'" -t 1 -c:v libx264 -pix_fmt yuv420p "$tmp/test.mp4"
# Validate both halves independently of the compositor capture.
ffmpeg -v error -i "$tmp/test.mp4" -vf fps=4,scale=1:1 -pix_fmt rgb24 -f rawvideo "$tmp/colors"
python3 - "$tmp/colors" <<'PYTEST'
import pathlib, sys
data = pathlib.Path(sys.argv[1]).read_bytes()
print("Decoded test input", list(data))
assert data[0] > 180 and data[2] < 70 and data[-1] > 180 and data[-3] < 70
PYTEST
unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
mkdir -p "$tmp/labwc"
touch "$tmp/labwc/autostart"
WLR_HEADLESS_OUTPUTS=1 labwc -C "$tmp/labwc" &
server=$!
for i in {1..250}; do
	kill -0 "$server"
	for socket in "$tmp"/wayland-*; do
		if [[ -S $socket ]]; then export WAYLAND_DISPLAY=${socket##*/}; break 2; fi
	done
	sleep .1
done
: "${WAYLAND_DISPLAY:?No headless output}"
./scripts/test-compositor.sh
target/amelie-video --palette assets/montmartre.png > "$tmp/still"
[[ $(stat -c %s "$tmp/still") == 1024 ]]
# Capture the actual background. A wide source must lose both outer bands.
python3 - "$tmp/wide.png" <<'PY'
from PIL import Image
import sys
im = Image.new("RGB", (800, 100), "red")
im.paste((0, 255, 0), (200, 0, 600, 100))
im.save(sys.argv[1])
PY
target/amelie-still "$tmp/wide.png" &
still=$!
python3 - <<'PY'
from PIL import Image
import io, subprocess, time
end = time.monotonic() + 15
while time.monotonic() < end:
	data = subprocess.check_output(['grim', '-t', 'ppm', '-'])
	im = Image.open(io.BytesIO(data)).convert('RGB')
	if all(im.getpixel((x, im.height // 2)) == (0, 255, 0)
	       for x in (0, im.width // 2, im.width - 1)):
		break
	time.sleep(.1)
else:
	raise AssertionError("Static wallpaper did not fill the output")
PY
kill "$still"
wait "$still" || :
still=
AMELIE_PALETTE="$tmp/sample" AMELIE_VIDEO_VERBOSE=1 target/amelie-video "$tmp/test.mp4" > "$tmp/status" &
player=$!
for i in {1..250}; do
	kill -0 "$player"
	if grep -q 'hwdec-current=' "$tmp/status"; then break; fi
	sleep .1
done
grep "hwdec-current=" "$tmp/status"
python3 - "$tmp/sample" <<'PY'
import io, pathlib, subprocess, sys, time
sample = pathlib.Path(sys.argv[1])
hues = set()
from PIL import Image
colors = []
end = time.monotonic() + 12
while time.monotonic() < end:
	if sample.exists():
		pixels = sample.read_bytes()
		assert len(pixels) == 1024
		red, green, blue = pixels[544:547]
		if red > 180 and max(green, blue) < 70:
			hues.add('red')
		if blue > 180 and max(red, green) < 70:
			hues.add('blue')
	data = subprocess.check_output(['grim', '-t', 'ppm', '-'])
	im = Image.open(io.BytesIO(data)).convert('RGB')
	r, g, b = im.getpixel((im.width // 2, im.height // 2))
	color = 'red' if r > 180 and max(g, b) < 70 else 'blue' if b > 180 and max(r, g) < 70 else None
	if color and (not colors or colors[-1] != color):
		colors.append(color)
		if len(colors) >= 5 and len(hues) == 2:
			break
	time.sleep(.1)
print("Observed frames", colors, "last pixel", (r,g,b))
assert hues == {"red", "blue"}, hues
assert len(colors) >= 5, "Expected two video loops"
PY
kill -0 "$player"

# Use only the isolated compositor and a private, temporary PAM database.
mkdir -p "$tmp/pam" "$tmp/config-home/ai-wallpaper"
matrix=${AMELIE_TEST_PAM_MATRIX:-$(dpkg -L libpam-wrapper | grep '/pam_matrix.so$')}
wrapper=${AMELIE_TEST_PAM_WRAPPER:-$(dpkg -L libpam-wrapper | grep '/libpam_wrapper.so$')}
test -r "$wrapper" && test -r "$matrix" || exit 1
printf 'auth required pam_deny.so\naccount required pam_deny.so\n' > "$tmp/pam/other"
printf '%s:amelietest:system-auth\n' "$(id -un)" > "$tmp/users"
printf 'auth required %s passdb=%s/users\naccount required %s passdb=%s/users\n' "$matrix" "$tmp" "$matrix" "$tmp" > "$tmp/pam/system-auth"
printf '{"activeId":"test","history":[{"id":"test","videoFile":"%s/test.mp4"}]}' "$tmp" > "$tmp/config-home/ai-wallpaper/state.json"
testbin=$(cargo test --release --manifest-path session/video/Cargo.toml --locked --target-dir target/video --bin amelie-lock --no-run --message-format=json |
    jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
LD_PRELOAD="$wrapper" PAM_WRAPPER=1 PAM_WRAPPER_DEBUGLEVEL=2 PAM_WRAPPER_SERVICE_DIR="$tmp/pam" "$testbin" --ignored --exact auth::private_pam_stack
# The login fixture owns a separate socket and both bus addresses in its
# test process. Losing the private service can never reach the host login1.
cat > "$tmp/login.conf" <<BUS
<busconfig>
	<type>session</type>
	<listen>unix:path=$tmp/login-bus</listen>
	<auth>EXTERNAL</auth>
	<policy context="default">
		<allow send_destination="*" eavesdrop="false"/>
		<allow receive_sender="*"/>
		<allow own="*"/>
	</policy>
</busconfig>
BUS
AMELIE_TEST_PAM_WRAPPER="$wrapper" AMELIE_TEST_PAM_DIR="$tmp/pam" AMELIE_TEST_CONFIG="$tmp/config-home" \
	DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/login-bus" dbus-run-session --config-file="$tmp/login.conf" -- \
	cargo test --locked -p amelie-compositor --features standalone lock_on_smithay -- --ignored --nocapture
# Keep a keyboard attached to the otherwise input-less headless seat.
wtype -s 5000 -d 80 wrong -k Return -s 5500 -k Escape -d 80 amelietest -k Return -s 3000 &
keyboard=$!
sleep .5
kill -0 "$keyboard"
XDG_CONFIG_HOME="$tmp/config-home" LD_PRELOAD="$wrapper" PAM_WRAPPER=1 PAM_WRAPPER_DEBUGLEVEL=2 PAM_WRAPPER_SERVICE_DIR="$tmp/pam" target/amelie-lock > "$tmp/ready" &
locker=$!
for i in {1..150}; do
	kill -0 "$locker"
	if [[ -s $tmp/ready ]]; then break; fi
	sleep .1
done
[[ -s $tmp/ready ]]
head -n1 "$tmp/ready" | grep -qx ''
echo "Lock acknowledged"
sleep 7
kill -0 "$locker"
echo "Still locked after wrong password"
for i in {1..100}; do
	if ! kill -0 "$locker" 2>/dev/null; then break; fi
	sleep .1
done
if kill -0 "$locker" 2>/dev/null; then echo "Unlock failed"; exit 1; fi
wait "$locker"
locker=
echo "Unlocked through private PAM stack"
