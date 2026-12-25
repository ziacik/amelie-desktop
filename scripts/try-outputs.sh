#!/usr/bin/env bash
# Interactive trial inside the current Wayland desktop.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${WAYLAND_DISPLAY:?Spustite v relácii Wayland}"
unset WAYLAND_SOCKET
cargo build --locked -p amelie-compositor
target/debug/amelie-compositor --virtual-outputs &
pid=$!
cleanup() {
	kill -TERM "$pid" 2>/dev/null || :
	wait "$pid" || :
}
trap cleanup EXIT
export WAYLAND_DISPLAY="amelie-$pid"
for i in {1..150}; do
	kill -0 "$pid"
	if [[ -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ]]; then
		foot -c /dev/null --title='Presun okna – Alt+Shift+←/→'
		exit
	fi
	sleep .1
done
echo "Vnorená plocha neodpovedá." >&2
exit 1
