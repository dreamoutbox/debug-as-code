#!/usr/bin/env bash
# Build (if needed) and run a .dbac script against examples/curl.
#
# Example usage:
#   ./examples/curl/debug.sh
#   PORT=19090 BASE_URL=http://127.0.0.1:19090 ./examples/curl/debug.sh

set -euo pipefail

EXAMPLE_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$EXAMPLE_DIR/../.." && pwd)"
DBAC_BIN="$REPO_ROOT/target/debug/dbac"

SCRIPT_NAME="curl"
if [ "$#" -gt 0 ] && [[ "$1" != -* ]]; then
    SCRIPT_NAME="${1%.dbac}"
    shift
fi

SCRIPT_PATH="$EXAMPLE_DIR/dbacs/${SCRIPT_NAME}.dbac"
if [ ! -f "$SCRIPT_PATH" ]; then
    echo "Script not found: $SCRIPT_PATH" >&2
    exit 1
fi

export NO_PROXY="${NO_PROXY:+${NO_PROXY},}127.0.0.1,localhost"
export no_proxy="${no_proxy:+${no_proxy},}127.0.0.1,localhost"

if [ ! -x "$DBAC_BIN" ]; then
    cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --bin dbac
fi

cargo build --manifest-path "$EXAMPLE_DIR/Cargo.toml" --quiet

exec "$DBAC_BIN" "$@" "$SCRIPT_PATH"
