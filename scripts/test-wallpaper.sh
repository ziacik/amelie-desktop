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
cat > "$tmp/amelie-still" <<'STUB'
#!/usr/bin/env bash
if [[ $1 == --palette ]]; then
	head -c 1024 /dev/zero
	exit 0
fi
if [[ ${!#} == */montmartre.png && ! -e $log.retry ]]; then
	touch "$log.retry"
	exit 1
fi
echo "${0##*/} $*" >> "$log"
[[ ${!#} != */broken.mp4 ]] || exit 1
exec /bin/sleep 60
STUB
ln -s amelie-still "$tmp/amelie-video"
cp "$1" "$tmp/wallpaper"
printf '#!/bin/sh\nexec /bin/sleep 0.05\n' > "$tmp/sleep"
chmod +x "$tmp/amelie-still" "$tmp/sleep"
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
"$tmp/wallpaper" &
job=$!
expect "amelie-still $tmp/montmartre.png"
select_entry a "movie 1.mp4"
expect "amelie-video $tmp/movie 1.mp4"
[[ -f $WAYLAND_DISPLAY.amelie-video ]]
select_entry b "movie 1.mp4"
expect "amelie-still $tmp/photo.jpg"
select_entry a broken.mp4
for ((i=0;i<100;i++)); do
	if grep -Fq "amelie-video $tmp/broken.mp4" "$log"; then break; fi
	/bin/sleep 0.03
done
grep -Fq "amelie-video $tmp/broken.mp4" "$log"
expect "amelie-still $tmp/photo.jpg"
[[ ! -e $WAYLAND_DISPLAY.amelie-video ]]
select_entry a "movie 1.mp4"
expect "amelie-video $tmp/movie 1.mp4"
rm "$tmp/movie 1.mp4"
expect "amelie-still $tmp/photo.jpg"
touch "$tmp/movie 1.mp4"
expect "amelie-video $tmp/movie 1.mp4"
rm "$tmp/amelie-video"
expect "amelie-still $tmp/photo.jpg"
rm "$tmp/photo.jpg"
expect "amelie-still $tmp/montmartre.png"
rm "$WAYLAND_DISPLAY"
wait "$job"
[[ ! -e $WAYLAND_DISPLAY.amelie-palette ]]
job=
