#!/usr/bin/env bash
# Build dbac (if needed) and run a .dbac script in examples/shell.
#
# Example usage:
#   ./examples/shell/debug.sh

set -euo pipefail

EXAMPLE_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$EXAMPLE_DIR/../.." && pwd)"
DBAC_BIN="$REPO_ROOT/target/debug/dbac"

SCRIPT_NAME="shell"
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

exec "$DBAC_BIN" "$@" "$SCRIPT_PATH"
