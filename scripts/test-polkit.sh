#!/usr/bin/env bash
# The listener registers on an isolated bus. The test binary uses a synthetic
# login session and responses, never the distribution authentication helper.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
flags=$(pkg-config --cflags --libs polkit-agent-1 gio-unix-2.0)
testbin=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
	jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
cc -O2 -Wall -Wextra -Werror session/polkit/{agent,test-session}.c \
	-Wl,--wrap=polkit_unix_session_new_for_process_sync \
	-Wl,--wrap=polkit_agent_session_{initiate,cancel,response} \
	-o "$tmp/agent" $flags
unset DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
unset AMELIE_TEST_PAMAC
if [[ ${1:-} == --pamac ]]; then
	export AMELIE_TEST_PAMAC=1
fi
# No activation of real desktop or package-management services.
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
export XDG_RUNTIME_DIR="$tmp" HOME="$tmp" XDG_CONFIG_HOME="$tmp" XDG_CACHE_HOME="$tmp/cache"
export XDG_DATA_HOME="$tmp/share" XDG_STATE_HOME="$tmp/state"
export AMELIE_POLKIT_TEST="$tmp" LIBGL_ALWAYS_SOFTWARE=1
dbus-run-session --config-file="$tmp/bus.conf" -- bash -ec 'export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
	exec python3 scripts/test-polkit.py "$XDG_RUNTIME_DIR/agent"'
dbus-run-session --config-file="$tmp/bus.conf" -- bash -ec 'export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
	exec "$1" --ignored --nocapture --exact authorization::tests::private_agent' bash "$testbin"
