#!/usr/bin/env bash
# Keep the hardware test independent of the installed desktop and its rollback path.
set -euo pipefail
cd "$(dirname "$0")/.."
usage() {
	echo "Použitie: $0 install [Hz] | uninstall" >&2
	exit 2
}
case ${1:-} in
	install)
		(( $# == 1 )) || { (( $# == 2 )) && [[ $2 =~ ^[1-9][0-9]{0,3}$ ]]; } || usage
		;;
	uninstall) (( $# == 1 )) || usage ;;
	*) usage ;;
esac
root=${DESTDIR:-}
admin=()
if [[ -n $root ]]; then
	[[ $root == /* && -d $root && ! $root -ef / ]] || {
		echo "DESTDIR musí byť samostatný absolútny adresár." >&2
		exit 1
	}
elif (( EUID == 0 )); then
	echo "Skript spustite ako bežný používateľ." >&2
	exit 1
else
	admin=(sudo)
fi

dir="$root/usr/local/lib/amelie-standalone"
entry="$root/usr/share/wayland-sessions/amelie-standalone.desktop"
marker="$dir/.amelie-standalone-v1"
bin="$dir/amelie-compositor"
if [[ -L $dir || -L $entry || -L $marker || -L $bin ]] ||
	{ [[ -e $dir || -e $entry ]] && [[ ! -f $marker ]]; }; then
	echo "Cieľ už existuje a nepatrí testovacej relácii." >&2
	exit 1
fi

if [[ $1 == uninstall ]]; then
	[[ -f $marker ]] || exit 0
	"${admin[@]}" rm -f -- "$entry" "$bin" "$marker"
	"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$dir"
	exit 0
fi

if [[ -z $root ]]; then
	test -x /usr/bin/foot || { echo "Chýba /usr/bin/foot." >&2; exit 1; }
	cargo build --locked --release --target-dir target -p amelie-compositor --features standalone
fi
test -x target/release/amelie-compositor
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cp session/amelie-standalone.desktop "$tmp/session.desktop"
if (( $# == 2 )); then
	sed -i "/^Exec=/s/$/ --refresh $2/" "$tmp/session.desktop"
fi
"${admin[@]}" install -Dm644 /dev/null "$marker"
"${admin[@]}" install -m755 target/release/amelie-compositor "$bin"
"${admin[@]}" install -Dm644 "$tmp/session.desktop" "$entry"
printf 'Testovacia relácia je pripravená v %s\n' "$entry"
