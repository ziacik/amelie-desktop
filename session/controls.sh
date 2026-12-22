#!/usr/bin/env bash
# Keep the hardware controls independent of the display service.
set -euo pipefail
export LC_NUMERIC=C LC_MESSAGES=C
unset LC_ALL

message() {
	swayosd-client --custom-icon "$1" --custom-message "$2" || :
}

meter() {
	local percent=$2 fraction
	printf -v fraction '%d.%02d' "$((percent / 100))" "$((percent % 100))"
	(( percent <= 100 )) || fraction=1.00
	swayosd-client --custom-icon "$1" --custom-progress "$fraction" --custom-progress-text "$percent%" || :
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
				message microphone-sensitivity-muted-symbolic "Mikrofón vypnutý"
			else
				message audio-input-microphone-symbolic "Mikrofón zapnutý"
			fi
		elif [[ $state == *"[MUTED]"* ]]; then
			message audio-volume-muted-symbolic "Stíšené"
		else
			read -r _ volume _ <<< "$state"
			percent=$(awk -v v="$volume" 'BEGIN {print int(v * 100 + 0.5)}')
			icon=audio-volume-high-symbolic
			if (( percent == 0 )); then icon=audio-volume-muted-symbolic
			elif (( percent < 34 )); then icon=audio-volume-low-symbolic
			elif (( percent < 67 )); then icon=audio-volume-medium-symbolic
			fi
			meter "$icon" "$percent"
		fi ;;
	MonBrightnessUp|MonBrightnessDown|KbdBrightnessUp|KbdBrightnessDown|KbdLightOnOff)
		if [[ $1 == Kbd* ]]; then
			device=(-d '*kbd_backlight*')
			icon=keyboard-brightness-symbolic
		else
			device=(-c backlight -n1)
			icon=display-brightness-symbolic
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
		[[ $percent =~ ^[0-9]+%$ ]] && meter "$icon" "${percent%\%}" ;;
	AudioPlay) playerctl play-pause
		if [[ $(playerctl status) == Playing ]]; then
			message media-playback-start-symbolic "Prehrávanie"
		else
			message media-playback-pause-symbolic "Pozastavené"
		fi ;;
	AudioPause) playerctl pause && message media-playback-pause-symbolic "Pozastavené" ;;
	AudioNext) playerctl next && message media-skip-forward-symbolic "Ďalšia skladba" ;;
	AudioPrev) playerctl previous && message media-skip-backward-symbolic "Predošlá skladba" ;;
	AudioStop) playerctl stop && message media-playback-stop-symbolic "Zastavené" ;;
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
			if [[ $target == all ]]; then message airplane-mode-symbolic "Letový režim zapnutý"
			else message network-wireless-offline-symbolic "Wi-Fi vypnuté"; fi
		else
			rfkill unblock "$target"
			if [[ $target == all ]]; then message network-wireless-symbolic "Letový režim vypnutý"
			else message network-wireless-symbolic "Wi-Fi zapnuté"; fi
		fi ;;
	Print|Region)
		args=()
		if [[ $1 == Region ]]; then
			area=$(slurp) || exit 0
			args=(-g "$area")
		fi
		grim "${args[@]}" - | wl-copy --type image/png
		message camera-photo-symbolic "Snímka v schránke" ;;
	*) exit 2 ;;
esac
