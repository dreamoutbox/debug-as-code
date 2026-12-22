#!/usr/bin/env bash
# Run all unit/integration tests with cargo-nextest (serially, fail-fast) and doctests.
#
# Example usage:
#   ./scripts/test.sh

set -euo pipefail

cd "$(dirname "$0")/.."
cargo nextest run --test-threads 1 --fail-fast
cargo test --doc
