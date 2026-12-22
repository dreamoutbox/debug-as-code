#!/usr/bin/env bash
# Build (if needed) and run a .dbac script against examples/start_stop.
#
# Example usage:
#   ./examples/start_stop/debug.sh
#   ./examples/start_stop/debug.sh stop_kill
#   ./examples/start_stop/debug.sh start_stop --backend gdb

set -euo pipefail

EXAMPLE_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$EXAMPLE_DIR/../.." && pwd)"
DBAC_BIN="$REPO_ROOT/target/debug/dbac"

SCRIPT_NAME="start_stop"
if [ "$#" -gt 0 ] && [[ "$1" != -* ]]; then
    SCRIPT_NAME="${1%.dbac}"
    shift
fi

SCRIPT_PATH="$EXAMPLE_DIR/dbacs/${SCRIPT_NAME}.dbac"
if [ ! -f "$SCRIPT_PATH" ]; then
    echo "Script not found: $SCRIPT_PATH" >&2
    exit 1
fi

if [ ! -x "$DBAC_BIN" ]; then
    cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --bin dbac
fi

cargo build --manifest-path "$EXAMPLE_DIR/Cargo.toml" --quiet

exec "$DBAC_BIN" "$@" "$SCRIPT_PATH"
