#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export PATH="$tmp:$PATH"
cat > "$tmp/mock" <<'EOF'
#!/usr/bin/env bash
case ${0##*/} in
	wpctl) if [[ $1 == get-volume ]]; then echo "Volume: 0.45 ${MUTE:-}"; fi ;;
	brightnessctl) echo 'input::kbd_backlight,leds,2,67%,3' ;;
	amelie-desktop) echo "$*" ;;
	slurp) exit 1 ;;
	grim) echo png; exit "${FAIL:-0}" ;;
	wl-copy) cat >/dev/null ;;
esac
EOF
chmod +x "$tmp/mock"
for cmd in wpctl brightnessctl amelie-desktop slurp grim wl-copy; do
	ln -s mock "$tmp/$cmd"
done
run_key() { bash "$script" "$1"; }
cp "$1" "$tmp/controls.sh"
script="$tmp/controls.sh"
[[ $(run_key AudioRaiseVolume) == "feedback Hlasitosť 45" ]]
[[ $(MUTE='[MUTED]' run_key AudioMute) == *"Stíšené" ]]
[[ $(MUTE='[MUTED]' run_key AudioMicMute) == *"Mikrofón vypnutý" ]]
[[ $(run_key KbdBrightnessDown) == "feedback Klávesnica 67" ]]
[[ $(run_key Print) == *"Snímka v schránke" ]]
[[ -z $(run_key Region) ]]
if FAIL=1 run_key Print > "$tmp/result"; then exit 1; fi
[[ ! -s $tmp/result ]]
