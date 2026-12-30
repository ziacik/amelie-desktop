#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
flags=$(pkg-config --cflags --libs polkit-agent-1 gio-unix-2.0)
cc -O2 -Wall -Wextra -Werror -fstack-protector-strong -D_FORTIFY_SOURCE=2 \
	session/polkit/agent.c -o target/amelie-polkit $flags
