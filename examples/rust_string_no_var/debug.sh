#!/usr/bin/env bash
# Build (if needed) and run a .dbac script against examples/rust_string_no_var.
#
# Example usage:
#   ./examples/rust_string_no_var/debug.sh
#   ./examples/rust_string_no_var/debug.sh string_no_var
#   ./examples/rust_string_no_var/debug.sh string_no_var --backend gdb

set -euo pipefail

EXAMPLE_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$EXAMPLE_DIR/../.." && pwd)"
DBAC_BIN="$REPO_ROOT/target/debug/dbac"

SCRIPT_NAME="string_no_var"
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
