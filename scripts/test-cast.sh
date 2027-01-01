#!/usr/bin/env bash
# No display, portal, sound card, microphone or camera from the login session.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# == 0 ]]; then
	testbin=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	tmp=$(mktemp -d)
	source scripts/test-portal-runtime.sh
	unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY PIPEWIRE_REMOTE PIPEWIRE_CORE PIPEWIRE_RUNTIME_DIR PIPEWIRE_CONFIG_DIR PIPEWIRE_CONFIG_NAME WIREPLUMBER_CONFIG_DIR DBUS_SESSION_BUS_ADDRESS
	export AMELIE_CAST_TEST="$tmp" HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CURRENT_DESKTOP=Amelie
	trap 'cleanup_portal_runtime "$tmp"' EXIT
	export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
	export XDG_DESKTOP_PORTAL_DIR="$tmp/portals" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/no-system-bus"
	export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland NO_AT_BRIDGE=1
	mkdir -p "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_DESKTOP_PORTAL_DIR"
	cp session/portals/amelie.portal session/amelie-portals.conf "$XDG_DESKTOP_PORTAL_DIR/"
	cp session/amelie-portals.conf "$XDG_CONFIG_HOME/xdg-desktop-portal/"
	dbus-run-session -- "$0" "$testbin"
	exit
fi
[[ -n ${AMELIE_CAST_TEST:-} && $AMELIE_CAST_TEST == "$XDG_RUNTIME_DIR" && $HOME == "$AMELIE_CAST_TEST" ]]
pipewire &
server=$!
cleanup() {
	if [[ -n ${policy:-} ]]; then kill "$policy" 2>/dev/null || :; fi
	kill "$server" 2>/dev/null || :
	wait || :
}
trap cleanup EXIT
for i in {1..100}; do
	kill -0 "$server"
	if [[ -S $XDG_RUNTIME_DIR/pipewire-0 ]]; then break; fi
	sleep .05
done
[[ -S $XDG_RUNTIME_DIR/pipewire-0 ]]
if wireplumber --help | grep -q -- --profile; then
	wireplumber --profile=policy &
else
	# WirePlumber 0.4 loads Lua fragments. Disable all device monitors.
	conf=$XDG_CONFIG_HOME/wireplumber
	mkdir -p "$conf"/{main,bluetooth,policy}.lua.d
	printf 'alsa_monitor.enabled = false\nv4l2_monitor.enabled = false\nlibcamera_monitor.enabled = false\n' > "$conf/main.lua.d/90-private.lua"
	printf 'bluez_monitor.enabled = false\n' > "$conf/bluetooth.lua.d/90-private.lua"
	wireplumber &
fi
policy=$!
if [[ ${2:-} == projection ]]; then
	[[ $AMELIE_PROJECTION_TEST == "$XDG_RUNTIME_DIR" && $DBUS_SYSTEM_BUS_ADDRESS == "unix:path=$XDG_RUNTIME_DIR/bus"* ]]
	"$1" --ignored --nocapture --exact standalone::controls::tests::settings::projection::project_to_receiver
else
	"$1" --ignored --nocapture --exact cast::tests::private_portal
fi
