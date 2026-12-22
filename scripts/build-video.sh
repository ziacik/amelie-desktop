#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
flags=$(pkg-config --cflags --libs gtk+-wayland-3.0 gtk-layer-shell-0 mpv epoxy)
# pkg-config supplies a list of compiler and linker arguments.
# shellcheck disable=SC2086
"${CC:-cc}" -std=c11 ${CPPFLAGS:-} -O2 -Wall -Wextra -Werror session/video.c -o target/amelie-video $flags
target/amelie-video --check
