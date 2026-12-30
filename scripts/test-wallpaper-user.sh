#!/usr/bin/env bash
# Optional installed-session smoke test. Run only a temporary restore against
# synthetic history, without changing, starting or scheduling any user job.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
node=$(command -v node)
cli=$(command -v ai-wallpaper)
guard="$PWD/session/ai-wallpaper.service.d/amelie-wait-desktop"
mkdir "$tmp/ai-wallpaper"
ffmpeg -v error -f lavfi -i "color=red:s=160x90:r=12" -t 1 "$tmp/fake.mp4"
cp assets/montmartre.png "$tmp/background.png"
jq -n --arg root "$tmp" '{
	history:[{id:"sample", createdAt:"2026-01-01", file:($root+"/background.png"),
		videoFile:($root+"/fake.mp4"), applied:false}]
}' > "$tmp/ai-wallpaper/state.json"
cat > "$tmp/restore" <<'SCRIPT'
set -eu
[[ $XDG_CURRENT_DESKTOP == Amelie && $XDG_SESSION_DESKTOP == amelie ]]
[[ $WAYLAND_DISPLAY == amelie-* && -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ]]
[[ -f $1/ai-wallpaper/state.json && $1 != "$HOME" ]]
exec env -i HOME="$1" XDG_CONFIG_HOME="$1" PATH=/usr/bin:/bin \
	XDG_CURRENT_DESKTOP="$XDG_CURRENT_DESKTOP" XDG_SESSION_DESKTOP="$XDG_SESSION_DESKTOP" \
	WAYLAND_DISPLAY="$WAYLAND_DISPLAY" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
	"$2" "$3" restore 1
SCRIPT
# Exercise the condition under the real user manager, supplying only the
# trigger name. The private Smithay test covers delayed readiness and pixels.
systemd-run --user --pipe --collect --wait --quiet --property=Type=oneshot \
	--property=TimeoutStartSec=20s \
	--property="ExecCondition=/usr/bin/env TRIGGER_UNIT=ai-wallpaper.timer /usr/bin/bash \"$guard\"" \
	/usr/bin/bash "$tmp/restore" "$tmp" "$node" "$cli" | tee "$tmp/result"
grep -q 'Relácia pre dennú tapetu je pripravená.' "$tmp/result"
jq -e '.activeId == "sample" and .history[0].applied' "$tmp/ai-wallpaper/state.json"
