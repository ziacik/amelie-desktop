#!/usr/bin/env bash
# Keep the hardware test independent of the installed desktop and its rollback path.
set -euo pipefail
cd "$(dirname "$0")/.."
usage() {
	echo "Použitie: $0 install [Hz] | uninstall | install-smithay | uninstall-smithay" >&2
	exit 2
}
session=amelie-standalone
case ${1:-} in
	install)
		(( $# == 1 )) || { (( $# == 2 )) && [[ $2 =~ ^[1-9][0-9]{0,3}$ ]]; } || usage
		;;
	uninstall) (( $# == 1 )) || usage ;;
	install-smithay|uninstall-smithay)
		(( $# == 1 )) || usage
		session=amelie-smithay
		;;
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

dir="$root/usr/local/lib/$session"
entry="$root/usr/share/wayland-sessions/$session.desktop"
marker="$dir/.$session-v1"
bin="$dir/amelie-compositor"
shell="$dir/amelie-desktop"
if [[ -L $dir || -L $entry || -L $marker || -L $bin ]] ||
	{ [[ -e $dir || -e $entry ]] && [[ ! -f $marker ]]; }; then
	echo "Cieľ už existuje a nepatrí testovacej relácii." >&2
	exit 1
fi

if [[ $session == amelie-smithay && -L $shell ]]; then
	echo "Neplatný odkaz na súbor plochy." >&2
	exit 1
fi

if [[ $1 == uninstall || $1 == uninstall-smithay ]]; then
	[[ -f $marker ]] || exit 0
	if [[ $session == amelie-smithay ]]; then
		"${admin[@]}" rm -f -- "$shell"
	fi
	"${admin[@]}" rm -f -- "$entry" "$bin" "$marker"
	"${admin[@]}" rmdir --ignore-fail-on-non-empty -- "$dir"
	exit 0
fi

if [[ -z $root ]]; then
	test -x /usr/bin/foot || { echo "Chýba /usr/bin/foot." >&2; exit 1; }
	packages=(-p amelie-compositor)
	if [[ $session == amelie-smithay ]]; then
		test -x /usr/bin/gio || { echo "Chýba /usr/bin/gio." >&2; exit 1; }
		packages+=(-p amelie-desktop)
	fi
	cargo build --locked --release --target-dir target "${packages[@]}" --features amelie-compositor/standalone
fi
test -x target/release/amelie-compositor
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cp "session/$session.desktop" "$tmp/session.desktop"
if (( $# == 2 )); then
	sed -i "/^Exec=/s/$/ --refresh $2/" "$tmp/session.desktop"
fi
if [[ $session == amelie-smithay ]]; then test -x target/release/amelie-desktop; fi
"${admin[@]}" install -Dm644 /dev/null "$marker"
"${admin[@]}" install -m755 target/release/amelie-compositor "$bin"
if [[ $session == amelie-smithay ]]; then
	"${admin[@]}" install -m755 target/release/amelie-desktop "$shell"
fi
"${admin[@]}" install -Dm644 "$tmp/session.desktop" "$entry"
printf 'Relácia je pripravená v %s\n' "$entry"
