#!/usr/bin/env bash
# Check formatting and run clippy across all targets with warnings denied.
#
# Example usage:
#   ./scripts/lint.sh

set -euo pipefail

cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --all-targets -- -D warnings
