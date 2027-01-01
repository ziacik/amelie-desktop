#!/usr/bin/env bash
# Only virtual audio nodes on a private server. Never start a hardware monitor.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# == 0 ]]; then
	cargo build --locked -p amelie-desktop
	testbin=$(cargo test --locked -p amelie-desktop --bin amelie-desktop --no-run --message-format=json |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	desktop=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
		jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
	tmp=$(mktemp -d)
	trap 'rm -rf -- "$tmp"' EXIT
	unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY PIPEWIRE_REMOTE PIPEWIRE_CORE PIPEWIRE_RUNTIME_DIR PIPEWIRE_CONFIG_DIR PIPEWIRE_CONFIG_NAME WIREPLUMBER_CONFIG_DIR DBUS_SESSION_BUS_ADDRESS
	export AMELIE_AUDIO_TEST="$tmp" HOME="$tmp" XDG_RUNTIME_DIR="$tmp" XDG_CURRENT_DESKTOP=Amelie
	export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
	export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/no-system-bus"
	export LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=wayland NO_AT_BRIDGE=1
	export AMELIE_REDUCED_MOTION=1 XDG_SESSION_TYPE=wayland
	mkdir -p "$XDG_DATA_HOME/applications"
	sed "s|/usr/local/lib/amelie/amelie-desktop|$PWD/target/debug/amelie-desktop|g" \
		session/org.amelie.Settings.desktop > "$XDG_DATA_HOME/applications/org.amelie.Settings.desktop"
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
	dbus-run-session --config-file="$tmp/bus.conf" -- bash "$0" "$testbin" "$desktop"
	exit
fi
[[ -n ${AMELIE_AUDIO_TEST:-} && $AMELIE_AUDIO_TEST == "$XDG_RUNTIME_DIR" && $HOME == "$AMELIE_AUDIO_TEST" ]]
export PIPEWIRE_DEBUG=0
PIPEWIRE_REMOTE=amelie-absent "$1" --ignored --nocapture --exact settings::sound::tests::service_absent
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

device() {
	pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=test.$1 node.description=$1 media.class=Audio/$2 object.linger=true audio.position=[ FL FR ] priority.session=$3 }"
}
device Speakers Sink 1800
device Headphones Sink 1700
# Older policy managers rank sink monitors among input candidates, and
# wpctl 0.5.13 accepts only the base Audio/Source class for set-default.
# The two sources still use the same null adapter, with no hardware access.
device Microphone Source 2100
device Headset Source 2000
ready=false
for i in {1..100}; do
	kill -0 "$policy"
	if wpctl inspect @DEFAULT_AUDIO_SINK@ 2>/dev/null | grep -F 'node.name = "test.Speakers"' &&
		wpctl inspect @DEFAULT_AUDIO_SOURCE@ 2>/dev/null | grep -F 'node.name = "test.Microphone"'; then
		ready=true
		break
	fi
	sleep .05
done
if [[ $ready != true ]]; then
	wpctl status
	exit 1
fi
"$1" --ignored --nocapture --exact settings::sound::tests::isolated_audio
export XDG_DATA_DIRS="$XDG_DATA_HOME"
"$2" --ignored --nocapture --exact standalone::controls::tests::settings::settings_and_keys
"$2" --ignored --nocapture --exact standalone::controls::tests::settings::panel_suspend
