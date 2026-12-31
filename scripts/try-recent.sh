#!/usr/bin/env bash
# Keep the entire document exercise in a temporary catalog and private session bus.
set -euo pipefail
cd "$(dirname "$0")/.."
unset AMELIE_RECENT_CLIENT AMELIE_RECENT_PLANNER
if [[ ${1:-} == --codex || ${1:-} == --test-codex ]]; then
	export AMELIE_RECENT_PLANNER=codex
	# Resolve the local client before replacing HOME. It is run only by the
	# isolated provider and only after the user reviews the fixed question.
	AMELIE_RECENT_CLIENT=$(type -P codex || true)
	export AMELIE_RECENT_CLIENT
fi
case ${1:-nested} in
	nested|--codex)
		host=${WAYLAND_DISPLAY:?Start this from a Wayland session}
		if [[ $host != /* ]]; then host="$XDG_RUNTIME_DIR/$host"; fi
		[[ -S $host ]]
		cargo build --locked
		command=("$PWD/target/debug/amelie-compositor" --focus-recent)
		;;
	--test|--test-codex)
		cargo build --locked -p amelie-desktop
		client=$(cargo test --locked -p amelie-compositor --features standalone --no-run --message-format=json |
			jq -er 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable')
		command=("$client" --ignored --nocapture --exact focus::tests::recent::local_document)
		;;
	*) exit 2 ;;
esac
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
unset DISPLAY WAYLAND_SOCKET WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
export HOME=$root XDG_RUNTIME_DIR=$root XDG_CURRENT_DESKTOP=Amelie XDG_SESSION_TYPE=wayland
export XDG_DATA_HOME=$root/data XDG_DATA_DIRS=$root/data XDG_STATE_HOME=$root/state
export XDG_CONFIG_HOME=$root/config XDG_CACHE_HOME=$root/cache DBUS_SYSTEM_BUS_ADDRESS=unix:path=$root/no-bus
export AMELIE_RECENT_EXAMPLE=$root ICED_BACKEND=tiny-skia AMELIE_REDUCED_MOTION=1
if [[ -n ${host:-} ]]; then export WAYLAND_DISPLAY="$host"; else export LIBGL_ALWAYS_SOFTWARE=1; fi
mkdir -p "$XDG_DATA_HOME/applications"
entry="$XDG_DATA_HOME/applications/org.amelie.RecentSample.desktop"
target/debug/amelie-desktop sample-entry > "$entry"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$entry"; fi
cat > "$root/bus.conf" <<'BUS'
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
if [[ ${1:-} == --test ]]; then
	# The offline CI runner has no account or client. A missing client must
	# stop before the metadata prompt instead of selecting the fixture.
	AMELIE_RECENT_PLANNER=codex AMELIE_RECENT_CLIENT="$root/missing" \
		dbus-run-session --config-file="$root/bus.conf" -- "${command[@]}"
fi
dbus-run-session --config-file="$root/bus.conf" -- "${command[@]}"
