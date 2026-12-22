#!/usr/bin/env bash
# Keep the hardware controls independent of the panel.
set -euo pipefail
export LC_NUMERIC=C LC_MESSAGES=C
unset LC_ALL

message() {
	"${BASH_SOURCE[0]%/*}/amelie-desktop" feedback "$@" || :
}

case "$1" in
	AudioRaiseVolume|AudioLowerVolume|AudioMute|AudioMicMute)
		device=@DEFAULT_AUDIO_SINK@
		case "$1" in
			AudioRaiseVolume) wpctl set-volume -l 1 "$device" 5%+ ;;
			AudioLowerVolume) wpctl set-volume "$device" 5%- ;;
			AudioMute) wpctl set-mute "$device" toggle ;;
			AudioMicMute)
				device=@DEFAULT_AUDIO_SOURCE@
				wpctl set-mute "$device" toggle ;;
		esac
		state=$(LC_ALL=C wpctl get-volume "$device")
		if [[ $1 == AudioMicMute ]]; then
			if [[ $state == *"[MUTED]"* ]]; then
				message "Mikrofón vypnutý"
			else
				message "Mikrofón zapnutý"
			fi
		elif [[ $state == *"[MUTED]"* ]]; then
			message "Stíšené"
		else
			read -r _ volume _ <<< "$state"
			percent=$(awk -v v="$volume" 'BEGIN {print int(v * 100 + 0.5)}')
			message Hlasitosť "$percent"
		fi ;;
	MonBrightnessUp|MonBrightnessDown|KbdBrightnessUp|KbdBrightnessDown|KbdLightOnOff)
		if [[ $1 == Kbd* ]]; then
			device=(-d '*kbd_backlight*')
			label=Klávesnica
		else
			device=(-c backlight -n1)
			label=Jas
		fi
		case "$1" in
			MonBrightnessUp) step=+5% ;;
			MonBrightnessDown) step=5%- ;;
			KbdBrightnessUp) step=+1 ;;
			KbdBrightnessDown) step=1- ;;
			KbdLightOnOff)
				current=$(brightnessctl "${device[@]}" get)
				if (( current )); then step=0; else step=100%; fi ;;
		esac
		state=$(brightnessctl -m "${device[@]}" set "$step")
		IFS=, read -r _ _ _ percent _ <<< "$state"
		[[ $percent =~ ^[0-9]+%$ ]] && message "$label" "${percent%\%}" ;;
	AudioPlay) playerctl play-pause
		if [[ $(playerctl status) == Playing ]]; then
			message "Prehrávanie"
		else
			message "Pozastavené"
		fi ;;
	AudioPause) playerctl pause && message "Pozastavené" ;;
	AudioNext) playerctl next && message "Ďalšia skladba" ;;
	AudioPrev) playerctl previous && message "Predošlá skladba" ;;
	AudioStop) playerctl stop && message "Zastavené" ;;
	RFKill|WLAN)
		target=all
		[[ $1 == WLAN ]] && target=wlan
		states=()
		for radio in /sys/class/rfkill/rfkill*; do
			[[ -r $radio/soft ]] || continue
			[[ $target == all || $(<"$radio/type") == wlan ]] || continue
			states+=("$(<"$radio/soft")")
		done
		(( ${#states[@]} )) || exit 1
		if [[ ${states[*]} == *0* ]]; then
			rfkill block "$target"
			if [[ $target == all ]]; then message "Letový režim zapnutý"
			else message "Wi-Fi vypnuté"; fi
		else
			rfkill unblock "$target"
			if [[ $target == all ]]; then message "Letový režim vypnutý"
			else message "Wi-Fi zapnuté"; fi
		fi ;;
	Print|Region)
		args=()
		if [[ $1 == Region ]]; then
			area=$(slurp) || exit 0
			args=(-g "$area")
		fi
		grim "${args[@]}" - | wl-copy --type image/png
		message "Snímka v schránke" ;;
	*) exit 2 ;;
esac
