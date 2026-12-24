#!/usr/bin/env bash
# Run from a Wayland session. Only the probe connects to the nested display.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${WAYLAND_DISPLAY:?Start this test in a Wayland session}"
unset WAYLAND_SOCKET
host=$WAYLAND_DISPLAY
if [[ $host != /* ]]; then host="$XDG_RUNTIME_DIR/$host"; fi
identity=$(stat -Lc '%d:%i' "$host")
timeout 10 wayland-info >/dev/null

tmp=$(mktemp -d)
pid=
cleanup() {
	if [[ -n $pid ]]; then
		kill -KILL "$pid" 2>/dev/null || :
		wait "$pid" 2>/dev/null || :
	fi
	rm -rf -- "$tmp"
}
trap cleanup EXIT

target/debug/amelie-compositor >"$tmp/ready" &
pid=$!
nested=amelie-$pid
for i in {1..150}; do
	kill -0 "$pid"
	if grep -Fxq "WAYLAND_DISPLAY=$nested" "$tmp/ready"; then break; fi
	sleep .1
done
grep -Fx "WAYLAND_DISPLAY=$nested" "$tmp/ready"
socket="$XDG_RUNTIME_DIR/$nested"
[[ -S $socket && ! $socket -ef $host ]]
WAYLAND_DISPLAY="$nested" timeout 10 wayland-info >"$tmp/globals"
grep -F "'wl_compositor'" "$tmp/globals"

kill -TERM "$pid"
timeout 10 tail --pid="$pid" -s .1 -f /dev/null
wait "$pid"
pid=
[[ ! -e $socket && ! -e $socket.lock ]]
[[ $(stat -Lc '%d:%i' "$host") == "$identity" ]]
timeout 10 wayland-info >/dev/null
echo "Nested display closed and host display still responding."
