#!/usr/bin/env bash
# Run from a Wayland session. Only the probes and test terminals connect to the nested display.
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
	for client in "${first:-}" "${second:-}"; do
		if [[ -n $client ]]; then kill "$client" 2>/dev/null || :; fi
	done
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
for interface in wl_compositor wl_shm wl_seat wl_output xdg_wm_base; do
	grep -F "'$interface'" "$tmp/globals"
done

# Read actual PTY sizes. A disconnected peer must give the surviving terminal
# its space back, even when the peer never sends a destroy request.
WAYLAND_DISPLAY="$nested" foot -c /dev/null sh -c '
	while test ! -f "$1.close"; do
		stty size >> "$1"
		sleep .1
	done
' sh "$tmp/first" &
first=$!

# Foot starts with an 80x24 PTY. Wait for three matching samples after layout.
wait_for_columns() {
	local min=$1 max=$2 rows columns previous=0 count=0
	for i in {1..100}; do
		kill -0 "$first"
		if [[ -s $tmp/first ]]; then
			read -r rows columns < <(tail -1 "$tmp/first")
			if ((columns != previous)); then count=0; fi
			previous=$columns
			((++count))
			if ((count >= 3 && columns >= min && columns <= max)); then
				echo "$columns"
				return
			fi
		fi
		sleep .1
	done
	echo "Expected $min..$max columns, got ${columns:-none}" >&2
	return 1
}
full=$(wait_for_columns 1 65535)
WAYLAND_DISPLAY="$nested" foot -c /dev/null sleep 60 &
second=$!
split=$(wait_for_columns 1 "$((full - 1))")
kill -KILL "$second"
wait "$second" 2>/dev/null || :
second=
restored=$(wait_for_columns "$full" "$full")
echo "Terminal columns: $full -> $split -> $restored"
touch "$tmp/first.close"
timeout 10 tail --pid="$first" -s .1 -f /dev/null
wait "$first"
first=
WAYLAND_DISPLAY="$nested" timeout 10 wayland-info >/dev/null

kill -TERM "$pid"
timeout 10 tail --pid="$pid" -s .1 -f /dev/null
wait "$pid"
pid=
[[ ! -e $socket && ! -e $socket.lock ]]
[[ $(stat -Lc '%d:%i' "$host") == "$identity" ]]
timeout 10 wayland-info >/dev/null
echo "Nested display closed and host display still responding."
