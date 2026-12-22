#!/usr/bin/env bash
# Build all Cargo targets for dbac.
#
# Example usage:
#   ./scripts/build.sh

set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --all-targets
