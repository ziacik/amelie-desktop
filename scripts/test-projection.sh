#!/usr/bin/env bash
# Real monitor chooser, PipeWire and H.264. A synthetic NM link confines the
# encoded stream and receiver to loopback. No real user or system bus is used.
set -euo pipefail
cd "$(dirname "$0")/.."
testbin=
if [[ $# == 0 || ${1:-} == --isolated ]]; then
	cargo build --locked -p amelie-desktop
	testbin=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json-render-diagnostics |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	if [[ ${1:-} == --isolated ]]; then
		# Optional additional isolation on hosts with unprivileged user
		# namespaces. No host network, physical devices, buses or user files.
		mkdir -p target/projection-check
		exec /usr/bin/bwrap --unshare-all --new-session --die-with-parent --clearenv \
			--ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib /lib64 \
			--tmpfs /tmp --dev /dev --proc /proc --dir /run --dir "$PWD/compositor" \
			--ro-bind /etc/passwd /etc/passwd --ro-bind /etc/group /etc/group --ro-bind /etc/fonts /etc/fonts \
			--ro-bind /etc/machine-id /etc/machine-id --ro-bind /etc/dbus-1 /etc/dbus-1 \
			--setenv PATH /usr/bin --setenv LANG C.UTF-8 --chdir "$PWD" \
			--ro-bind "$PWD/scripts" "$PWD/scripts" --ro-bind "$PWD/session" "$PWD/session" \
			--ro-bind "$PWD/src/settings/connections/projection" "$PWD/src/settings/connections/projection" \
			--bind "$PWD/target/projection-check" "$PWD/target" \
			--ro-bind "$PWD/target/debug/amelie-desktop" "$PWD/target/debug/amelie-desktop" \
			--ro-bind "$testbin" /testbin -- bash ./scripts/test-projection.sh --prepared
	fi
elif [[ ${1:-} == --prepared ]]; then
	testbin=/testbin
fi
if [[ -n ${testbin:-} ]]; then
	tmp=$(mktemp -d /tmp/amelie-projection.XXXXXXXX)
	source scripts/test-portal-runtime.sh
	unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY PIPEWIRE_REMOTE PIPEWIRE_CORE PIPEWIRE_RUNTIME_DIR PIPEWIRE_CONFIG_DIR PIPEWIRE_CONFIG_NAME WIREPLUMBER_CONFIG_DIR DBUS_SESSION_BUS_ADDRESS PULSE_SERVER
	export AMELIE_PROJECTION_TEST="$tmp" AMELIE_CAST_TEST="$tmp" HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CURRENT_DESKTOP=Amelie
	trap 'cleanup_portal_runtime "$tmp"' EXIT
	export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
	export XDG_DESKTOP_PORTAL_DIR="$tmp/portals" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/bus"
	export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland NO_AT_BRIDGE=1 AMELIE_REDUCED_MOTION=1 XDG_SESSION_TYPE=wayland ICED_BACKEND=tiny-skia
	mkdir -p "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_DESKTOP_PORTAL_DIR"
	cp session/portals/amelie.portal session/amelie-portals.conf "$XDG_DESKTOP_PORTAL_DIR/"
	cp session/amelie-portals.conf "$XDG_CONFIG_HOME/xdg-desktop-portal/"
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
	/usr/bin/python3 -I scripts/test-projection.py
	dbus-run-session --config-file="$tmp/bus.conf" -- bash "$0" "$testbin"
	exit
fi
root=${AMELIE_PROJECTION_TEST:?}
[[ $root == /tmp/amelie-projection.* && $root == "$HOME" && $root == "$XDG_RUNTIME_DIR" ]]
[[ $DBUS_SESSION_BUS_ADDRESS == "unix:path=$root/bus"* && -S $root/bus ]]
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
/usr/bin/python3 -I scripts/test-projection-network.py &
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
dbus-run-session -- ./scripts/test-cast.sh "$1" projection
