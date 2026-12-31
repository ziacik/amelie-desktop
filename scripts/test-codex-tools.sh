#!/usr/bin/env bash
# The Python stub and Codex both run offline. No login, host bus or display.
set -euo pipefail
cd "$(dirname "$0")/.."
client=$(readlink -f "${AMELIE_RECENT_CLIENT:-$(command -v codex)}")
[[ -f $client && -x $client ]]
extra=()
case ${1:-check} in
	check) extra=(--ro-bind "$PWD/scripts/test-codex-isolation.c" /isolation.c) ;;
	request) ;;
	*) exit 2 ;;
esac
exec /usr/bin/bwrap --unshare-all --hostname example --new-session --die-with-parent --clearenv \
	--ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib /lib64 \
	--tmpfs /tmp --dev /dev --proc /proc --dir /client --dir /client/codex \
	--setenv HOME /client --setenv CODEX_HOME /client/codex --setenv PATH /usr/bin \
	--setenv LANG C.UTF-8 --chdir /tmp --ro-bind "$client" /opt/codex \
	--ro-bind "$PWD/scripts/codex-tools.py" /trial.py "${extra[@]}" \
	-- /usr/bin/python3 -I -u /trial.py "${1:-check}"
