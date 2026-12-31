#!/usr/bin/env bash
# No session services, host Wayland socket, or live notification daemon.
set -euo pipefail
cd "$(dirname "$0")/.."
desktop=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json-render-diagnostics |
	jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
tmp=$(mktemp -d /tmp/amelie-notifications.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY DBUS_SESSION_BUS_ADDRESS
export AMELIE_NOTIFICATION_TEST="$tmp" HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CURRENT_DESKTOP=Amelie
export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/no-system-bus"
export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland NO_AT_BRIDGE=1 XDG_SESSION_TYPE=wayland
export GSETTINGS_BACKEND=memory GIO_USE_VFS=local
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
dbus-run-session --config-file="$tmp/bus.conf" -- \
	"$desktop" --ignored --nocapture --exact notifications::tests::private_notifications
