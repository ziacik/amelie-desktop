# Shared by the installer and uninstaller. DESTDIR stages files without sudo.
root=${DESTDIR:-}
admin=()
if [[ -n $root ]]; then
	[[ $root == /* && -d $root && ! $root -ef / ]] || {
		echo "DESTDIR must be an existing absolute staging directory other than /." >&2
		exit 1
	}
elif (( EUID != 0 )); then
	admin=(sudo)
fi
dir="$root/usr/local/lib/amelie-desktop"
entry="$root/usr/share/wayland-sessions/amelie.desktop"
marker="$dir/.amelie-session-v1"

if [[ -L $dir || -L $entry || -L $marker ]] ||
	{ [[ -e $dir || -e $entry ]] && [[ ! -f $marker ]]; }; then
	echo "Unmanaged Amélie session files found. Leaving them untouched." >&2
	exit 1
fi
