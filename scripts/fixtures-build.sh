#!/usr/bin/env bash
# Build fixture binaries used by debugger integration tests.
#
# Example usage:
#   ./scripts/fixtures-build.sh

set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --manifest-path tests/fixtures/simple/Cargo.toml
cargo build --manifest-path tests/fixtures/web_server/Cargo.toml
