# Source only in the outer process that created the private runtime directory.
# The bus exits before the asynchronously activated documents portal has
# necessarily detached its FUSE mount. Never descend into an active mount.
cleanup_portal_runtime() {
	local root=${1:?missing test runtime}
	[[ -n ${AMELIE_CAST_TEST:-} && $root == "$AMELIE_CAST_TEST" && $root == "$XDG_RUNTIME_DIR" && $root != / ]] || return 1
	for _ in {1..100}; do
		if ! mountpoint -q -- "$root/doc"; then
			rm -rf --one-file-system -- "$root"
			return
		fi
		sleep .05
	done
	echo "Timed out waiting for the private document portal to unmount: $root/doc" >&2
	return 1
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
	set -euo pipefail
	test_root=$(mktemp -d)
	export AMELIE_CAST_TEST="$test_root" XDG_RUNTIME_DIR="$test_root"
	mkdir "$test_root/doc"
	probes=0
	# Simulate a mount still present after the test bus exits.
	mountpoint() {
		[[ $3 == "$test_root/doc" && -d $3 ]] && (( ++probes <= 3 ))
	}
	cleanup_portal_runtime "$test_root"
	[[ $probes == 4 && ! -d $test_root ]]
fi
