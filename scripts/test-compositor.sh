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

cargo test --locked -p amelie-compositor -- --ignored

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
for interface in wl_compositor wl_shm wl_seat wl_output xdg_wm_base zxdg_output_manager_v1 wp_viewporter zwlr_layer_shell_v1; do
	grep -F "'$interface'" "$tmp/globals"
done

# A maximized client keeps its geometry while the floating client overlaps it.
sample_size() {
	local name=$1
	shift
	WAYLAND_DISPLAY="$nested" exec foot -c /dev/null "$@" sh -c '
		while test ! -f "$1.close"; do
			stty size >> "$1"
			sleep .1
		done
	' sh "$tmp/$name"
}

wait_for_columns() {
	local file=$1 pid=$2 rows columns previous=0 count=0
	for i in {1..100}; do
		kill -0 "$pid"
		if [[ -s $file ]]; then
			read -r rows columns < <(tail -1 "$file")
			if ((columns != previous)); then count=0; fi
			previous=$columns
			((++count))
			if ((count >= 3 && columns > 0)); then
				echo "$columns"
				return
			fi
		fi
		sleep .1
	done
	echo "Unstable terminal size" >&2
	return 1
}
sample_size first -m &
first=$!
full=$(wait_for_columns "$tmp/first" "$first")
sample_size second &
second=$!
floating=$(wait_for_columns "$tmp/second" "$second")
((floating < full))
[[ $(wait_for_columns "$tmp/first" "$first") == "$full" ]]
kill -KILL "$second"
wait "$second" 2>/dev/null || :
second=
[[ $(wait_for_columns "$tmp/first" "$first") == "$full" ]]
echo "Maximized columns: $full, floating: $floating"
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
