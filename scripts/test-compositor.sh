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
for interface in wl_compositor wl_shm wl_seat wl_data_device_manager wl_output xdg_wm_base xdg_wm_dialog_v1 zxdg_output_manager_v1 wp_viewporter wp_cursor_shape_manager_v1 zwlr_layer_shell_v1; do
	grep -F "'$interface'" "$tmp/globals"
done

# Neither the private locker capability nor capture is advertised to ordinary clients.
if grep -Eq "'(ext_session_lock_manager_v1|zwlr_screencopy_manager_v1|ext_image_copy_capture_manager_v1)'" "$tmp/globals"; then
	exit 1
fi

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
	local file=$1 pid=$2 start=0 columns
	local -a samples=()
	# Only count new observations from the terminal after each change in the stack.
	if [[ -f $file ]]; then start=$(wc -l < "$file"); fi
	for i in {1..100}; do
		kill -0 "$pid"
		if [[ -s $file ]]; then
			mapfile -t samples < "$file"
			if (( ${#samples[@]} >= start + 3 )); then
				columns=${samples[-1]##* }
				if [[ $columns =~ ^[1-9][0-9]*$ &&
					${samples[-2]##* } == "$columns" && ${samples[-3]##* } == "$columns" ]]; then
					echo "$columns"
					return
				fi
			fi
		fi
		sleep .1
	done
	echo "Unstable terminal size for ${file##*/}, samples since $start:" >&2
	if [[ -s $file ]]; then tail -5 "$file" >&2; fi
	return 1
}

# A slow producer can leave the initial width unchanged for several polls.
printf '24 80\n' > "$tmp/delayed"
(sleep .5; printf '30 120\n30 120\n30 120\n' >> "$tmp/delayed") &
writer=$!
reported=$(wait_for_columns "$tmp/delayed" "$$")
wait "$writer"
[[ $reported == 120 ]]

sample_size first -m &
first=$!
full=$(wait_for_columns "$tmp/first" "$first")
sample_size second &
second=$!
floating=$(wait_for_columns "$tmp/second" "$second")
echo "Maximized columns: $full, floating: $floating"
((floating < full))
current=$(wait_for_columns "$tmp/first" "$first")
echo "Maximized columns during overlap: $current"
[[ $current == "$full" ]]
kill -KILL "$second"
wait "$second" 2>/dev/null || :
second=
current=$(wait_for_columns "$tmp/first" "$first")
echo "Maximized columns after disconnect: $current"
[[ $current == "$full" ]]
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

# Probe the actual wl_output globals in a second, isolated host window.
target/debug/amelie-compositor --virtual-outputs >"$tmp/virtual" &
pid=$!
nested=amelie-$pid
wait_for_outputs() {
	local expected=$1
	for i in {1..150}; do
		kill -0 "$pid"
		if grep -Fxq "WAYLAND_DISPLAY=$nested" "$tmp/virtual"; then
			WAYLAND_DISPLAY="$nested" timeout 10 wayland-info >"$tmp/globals"
			if [[ $(grep -c "interface: 'wl_output'" "$tmp/globals") == "$expected" ]]; then
				echo "Virtual outputs: $expected"
				return
			fi
		fi
		sleep .1
	done
	echo "Expected $expected virtual outputs" >&2
	return 1
}
wait_for_outputs 3
kill -USR1 "$pid"
wait_for_outputs 2
kill -USR1 "$pid"
wait_for_outputs 3
kill -TERM "$pid"
timeout 10 tail --pid="$pid" -s .1 -f /dev/null
wait "$pid"
pid=
[[ ! -e $XDG_RUNTIME_DIR/$nested && ! -e $XDG_RUNTIME_DIR/$nested.lock ]]
[[ $(stat -Lc '%d:%i' "$host") == "$identity" ]]
timeout 10 wayland-info >/dev/null
