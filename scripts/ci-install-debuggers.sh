#!/usr/bin/env bash
# Install lldb-19, gdb, and curl on Ubuntu 24.04 CI runners and expose
# lldb-dap on PATH (Ubuntu packages it as /usr/bin/lldb-dap-19).
#
# Example usage:
#   ./scripts/ci-install-debuggers.sh

set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
    SUDO="sudo"
else
    SUDO=""
fi

$SUDO apt-get update
$SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    lldb-19 \
    gdb \
    curl

# src/backend/lldb_adapter.rs spawns `lldb-dap`, while Ubuntu 24.04 installs `lldb-dap-19`.
$SUDO ln -sf /usr/bin/lldb-dap-19 /usr/local/bin/lldb-dap

# Verify tools are available. Never run `lldb-dap --version` because lldb-dap 19.1.1
# ignores unknown flags and blocks waiting on stdin.
command -v lldb-dap
lldb-19 --version
gdb --version | head -n 1
curl --version | head -n 1
