#!/usr/bin/env bash
# No network or Bluetooth hardware. Both bus addresses refer to one private socket.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# == 0 ]]; then
	cargo build --locked -p amelie-desktop
	testbin=$(cargo test --locked -p amelie-desktop --bin amelie-desktop --no-run --message-format=json |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	desktop=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	tmp=$(mktemp -d /tmp/amelie-connections.XXXXXXXX)
	trap 'rm -rf -- "$tmp"' EXIT
	unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY DBUS_SESSION_BUS_ADDRESS PIPEWIRE_REMOTE PIPEWIRE_CORE PIPEWIRE_RUNTIME_DIR PULSE_SERVER
	export AMELIE_CONNECTIONS_TEST="$tmp" HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CURRENT_DESKTOP=Amelie
	export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
	export XDG_DATA_DIRS="$tmp/data" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/bus"
	export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland NO_AT_BRIDGE=1
	export AMELIE_REDUCED_MOTION=1 XDG_SESSION_TYPE=wayland ICED_BACKEND=tiny-skia
	mkdir -p "$XDG_DATA_HOME/applications"
	sed "s|/usr/local/lib/amelie/amelie-desktop|$PWD/target/debug/amelie-desktop|g" \
		session/org.amelie.Settings.desktop > "$XDG_DATA_HOME/applications/org.amelie.Settings.desktop"
	cat > "$tmp/bus.conf" <<BUS
<busconfig>
	<type>session</type>
	<listen>unix:path=$tmp/bus</listen>
	<auth>EXTERNAL</auth>
	<policy context="default">
		<allow send_destination="*" eavesdrop="false"/>
		<allow receive_sender="*"/>
		<allow own="*"/>
	</policy>
</busconfig>
BUS
	dbus-run-session --config-file="$tmp/bus.conf" -- bash "$0" "$testbin" "$desktop"
	exit
fi
root=${AMELIE_CONNECTIONS_TEST:?private session required}
[[ $root == /tmp/amelie-connections.* && $root == "$HOME" && $root == "$XDG_RUNTIME_DIR" ]]
[[ $DBUS_SESSION_BUS_ADDRESS == "unix:path=$root/bus"* && -S $root/bus ]]
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
/usr/bin/python3 -I scripts/test-connections.py &
service=$!
cleanup() {
	kill "$service" 2>/dev/null || :
	wait "$service" || :
}
trap cleanup EXIT
for i in {1..100}; do
	kill -0 "$service"
	if [[ -f $root/ready ]]; then break; fi
	sleep .05
done
[[ -f $root/ready ]]
"$1" --ignored --nocapture --exact settings::connections::tests::private_services
"$1" --ignored --nocapture --exact settings::power::tests::private_profiles
: > "$root/events"
"$2" --ignored --nocapture --exact standalone::controls::tests::settings::connections::connection_pages
grep -Fxq join-protected "$root/events"
