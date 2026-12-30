#!/usr/bin/env bash
# Called with the live socket of a private Smithay test. No systemd, network,
# installed service or real wallpaper state is needed.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -S $1 ]]
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
guard=session/ai-wallpaper.service.d/amelie-wait-desktop
export XDG_RUNTIME_DIR="$tmp" PATH="$tmp:$PATH"
ln -s "$1" "$tmp/amelie-123"
ln -s "$1" "$tmp/wayland-7"
touch "$tmp/amelie-regular"
cat > "$tmp/systemctl" <<'STUB'
#!/usr/bin/env bash
set -eu
[[ "$*" == "--user show-environment" ]]
cd "$XDG_RUNTIME_DIR"
echo probe >> calls
cat manager
STUB
cat > "$tmp/sleep" <<'STUB'
#!/usr/bin/env bash
set -eu
cd "$XDG_RUNTIME_DIR"
if [[ -f ready ]]; then mv ready manager; fi
if [[ -f tomorrow ]]; then mv tomorrow date-value; fi
STUB
cat > "$tmp/date" <<'STUB'
#!/usr/bin/env bash
cat "$XDG_RUNTIME_DIR/date-value"
STUB
echo today > "$tmp/date-value"
chmod +x "$tmp/systemctl" "$tmp/sleep" "$tmp/date"
unset TRIGGER_UNIT
bash "$guard"
[[ ! -e $tmp/calls ]]

export TRIGGER_UNIT=ai-wallpaper.timer
# Inherited state can describe yesterday's desktop. Only the manager can
# publish a session to a service that is already waiting at login.
export XDG_CURRENT_DESKTOP=Amelie XDG_SESSION_DESKTOP=amelie WAYLAND_DISPLAY=amelie-123
for initial in "" "WAYLAND_DISPLAY=amelie-123" "XDG_CURRENT_DESKTOP=Amelie" \
	$'WAYLAND_DISPLAY=amelie-123\nXDG_CURRENT_DESKTOP=GNOME' \
	$'WAYLAND_DISPLAY=amelie-regular\nXDG_SESSION_DESKTOP=amelie' \
	$'WAYLAND_DISPLAY=amelie-123\nXDG_CURRENT_DESKTOP=AmelieTest'; do
	printf '%s\n' "$initial" > "$tmp/manager"
	printf 'XDG_CURRENT_DESKTOP=Amelie\nXDG_SESSION_DESKTOP=amelie\nWAYLAND_DISPLAY=amelie-123\n' > "$tmp/ready"
	: > "$tmp/calls"
	timeout 5 bash "$guard" > "$tmp/log"
	[[ $(wc -l < "$tmp/calls") == 2 && ! -e $tmp/ready ]]
done
unset XDG_CURRENT_DESKTOP XDG_SESSION_DESKTOP WAYLAND_DISPLAY
for value in XDG_CURRENT_DESKTOP=Amelie:Other XDG_SESSION_DESKTOP=amelie AMELIE_SESSION=1; do
	printf '%s\nWAYLAND_DISPLAY=amelie-123\n' "$value" > "$tmp/manager"
	timeout 5 bash "$guard" > "$tmp/log"
done
for desktop in GNOME COSMIC; do
	printf 'XDG_CURRENT_DESKTOP=%s\nWAYLAND_DISPLAY=wayland-7\n' "$desktop" > "$tmp/manager"
	timeout 5 bash "$guard" > "$tmp/log"
done

printf 'PRIVATE_TEST_VALUE=private\nWAYLAND_DISPLAY=amelie-missing\nXDG_CURRENT_DESKTOP=Amelie\n' > "$tmp/manager"
echo tomorrow > "$tmp/tomorrow"
if timeout 5 bash "$guard" > "$tmp/log" 2>&1; then exit 1; else [[ $? == 1 ]]; fi
grep -q 'preskočila' "$tmp/log"
if grep -q 'private' "$tmp/log"; then exit 1; fi

# Finish as a delayed calendar activation, immediately before the caller
# commits its synthetic video in the same format as ai-wallpaper.
: > "$tmp/manager"
printf 'XDG_CURRENT_DESKTOP=Amelie\nXDG_SESSION_DESKTOP=amelie\nWAYLAND_DISPLAY=amelie-123\n' > "$tmp/ready"
timeout 5 bash "$guard"
