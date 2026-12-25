#!/usr/bin/env bash
# Build example binaries used by debugger integration tests and examples.
#
# Example usage:
#   ./scripts/fixtures-build.sh

set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --manifest-path examples/cli_simple/Cargo.toml
cargo build --manifest-path examples/curl/Cargo.toml
cargo build --manifest-path examples/return_value/Cargo.toml
cargo build --manifest-path examples/rust_string/Cargo.toml
cargo build --manifest-path examples/stack_frames/Cargo.toml
cargo build --manifest-path examples/start_stop/Cargo.toml
cargo build --manifest-path examples/web_server/Cargo.toml
