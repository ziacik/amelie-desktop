#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
job=
cleanup() {
	if [[ -n $job ]]; then
		kill "$job" 2>/dev/null || :
		wait "$job" 2>/dev/null || :
	fi
	rm -rf -- "$tmp"
}
trap cleanup EXIT
export PATH="$tmp:$PATH" WAYLAND_DISPLAY="$tmp/display" XDG_CONFIG_HOME="$tmp/config"
export log="$tmp/log"
state="$XDG_CONFIG_HOME/ai-wallpaper/state.json"
mkdir -p "$(dirname "$state")"
touch "$WAYLAND_DISPLAY" "$tmp/photo.jpg" "$tmp/movie 1.mp4" "$tmp/broken.mp4"
cat > "$tmp/swaybg" <<'STUB'
#!/usr/bin/env bash
echo "${0##*/} $*" >> "$log"
[[ ${!#} != */broken.mp4 ]] || exit 1
exec /bin/sleep 60
STUB
ln -s swaybg "$tmp/mpvpaper"
printf '#!/bin/sh\nexec /bin/sleep 0.05\n' > "$tmp/sleep"
chmod +x "$tmp/swaybg" "$tmp/sleep"
expect() {
	for ((i=0;i<100;i++)); do
		if [[ -f $log ]] && [[ $(tail -1 "$log") == *"$1" ]]; then return; fi
		/bin/sleep 0.03
	done
	cat "$log" >&2
	exit 1
}
select_entry() {
	printf '{"activeId":"%s","history":[{"id":"a","file":"%s/photo.jpg","videoFile":"%s/%s"},{"id":"b","file":"%s/photo.jpg"}]}' "$1" "$tmp" "$tmp" "$2" "$tmp" > "$state.tmp"
	mv "$state.tmp" "$state"
}
"$1" &
job=$!
expect "/montmartre.png"
select_entry a "movie 1.mp4"
expect "ALL $tmp/movie 1.mp4"
grep -q 'mpvpaper -p -o no-audio loop-file=inf' "$log"
select_entry b "movie 1.mp4"
expect "swaybg -m fill -i $tmp/photo.jpg"
select_entry a broken.mp4
for ((i=0;i<100;i++)); do
	if grep -Fq "ALL $tmp/broken.mp4" "$log"; then break; fi
	/bin/sleep 0.03
done
grep -Fq "ALL $tmp/broken.mp4" "$log"
expect "swaybg -m fill -i $tmp/photo.jpg"
rm "$tmp/photo.jpg"
expect "/montmartre.png"
rm "$WAYLAND_DISPLAY"
wait "$job"
job=
