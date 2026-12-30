#!/usr/bin/env bash
# A separate session bus keeps both GApplication and the file manager away
# from the owner's desktop, home directory and running Nautilus instance.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked -p amelie-desktop
bin=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
	jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
unset WAYLAND_SOCKET DISPLAY DBUS_SESSION_BUS_ADDRESS XDG_ACTIVATION_TOKEN DESKTOP_STARTUP_ID
export HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/share"
export XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_DIRS=/usr/share
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/no-system" WAYLAND_DISPLAY=display
export XDG_CURRENT_DESKTOP=Amelie XDG_SESSION_TYPE=wayland GDK_BACKEND=wayland
export GSETTINGS_BACKEND=memory GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 NO_AT_BRIDGE=1
export GTK_USE_PORTAL=0 AMELIE_NAUTILUS_TEST="$tmp" LC_ALL=C.UTF-8
mkdir -p "$tmp/proof" "$tmp/config/amelie"
printf 'org.gnome.Nautilus\n' > "$tmp/config/amelie/pins"
# Only programs launched by the test. Do not autostart indexers or portals.
cat > "$tmp/bus.conf" <<'BUS'
<busconfig>
	<type>session</type>
	<listen>unix:tmpdir=/tmp</listen>
	<auth>EXTERNAL</auth>
	<policy context="default">
		<allow send_destination="*" eavesdrop="false"/>
		<allow receive_sender="*"/>
		<allow own="*"/>
	</policy>
</busconfig>
BUS
dbus-run-session --config-file="$tmp/bus.conf" -- "$bin" --ignored --nocapture --exact focus::tests::nautilus::relaunch
