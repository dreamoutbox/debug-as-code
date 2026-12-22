#!/usr/bin/env sh
# Download a dbac GitHub Release archive for the detected OS and architecture,
# verify its SHA-256 checksum, and install the dbac binary into $HOME/.local/bin.
#
# Example usages:
#   curl -fsSL https://raw.githubusercontent.com/dreamoutbox/debug-as-code/main/scripts/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/dreamoutbox/debug-as-code/main/scripts/install.sh | VERSION=v0.1.0 sh
#   INSTALL_DIR="$HOME/.local/bin" ./scripts/install.sh

set -eu

REPO="${REPO:-dreamoutbox/debug-as-code}"
VERSION="${VERSION:-latest}"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
TARGET="${TARGET:-}"
BASE_URL="${BASE_URL:-}"

require_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "Error: required command '$1' not found on PATH" >&2
        exit 1
    fi
}

require_cmd curl
require_cmd tar
require_cmd install
require_cmd mktemp

if command -v sha256sum >/dev/null 2>&1; then
    CHECKSUM_TOOL="sha256sum"
elif command -v shasum >/dev/null 2>&1; then
    CHECKSUM_TOOL="shasum"
else
    echo "Error: neither sha256sum nor shasum found on PATH" >&2
    exit 1
fi

if [ -z "$TARGET" ]; then
    OS="$(uname -s)"
    ARCH="$(uname -m)"
    case "${OS}:${ARCH}" in
        Linux:x86_64 | Linux:amd64)
            TARGET="x86_64-unknown-linux-gnu"
            ;;
        Darwin:arm64 | Darwin:aarch64)
            TARGET="aarch64-apple-darwin"
            ;;
        Darwin:x86_64)
            TARGET="x86_64-apple-darwin"
            ;;
        *)
            echo "Error: unsupported platform ${OS}/${ARCH}" >&2
            exit 1
            ;;
    esac
fi

if [ "$VERSION" = "latest" ]; then
    EFFECTIVE_URL="$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest")"
    case "$EFFECTIVE_URL" in
        */releases/tag/*)
            VERSION="${EFFECTIVE_URL##*/}"
            ;;
        *)
            echo "Error: could not resolve latest release tag for ${REPO}; pass VERSION=vX.Y.Z" >&2
            exit 1
            ;;
    esac
fi

if [ -z "$BASE_URL" ]; then
    BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
fi

ARCHIVE_BASENAME="dbac-${VERSION}-${TARGET}"
ARCHIVE="${ARCHIVE_BASENAME}.tar.gz"
CHECKSUM="${ARCHIVE}.sha256"

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

echo "Downloading ${BASE_URL}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/${CHECKSUM}" -o "${TMP_DIR}/${CHECKSUM}"

if [ "$CHECKSUM_TOOL" = "sha256sum" ]; then
    (cd "$TMP_DIR" && sha256sum -c "$CHECKSUM")
else
    (cd "$TMP_DIR" && shasum -a 256 -c "$CHECKSUM")
fi

tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "$TMP_DIR"
mkdir -p "$INSTALL_DIR"
install -m 755 "${TMP_DIR}/${ARCHIVE_BASENAME}/dbac" "${INSTALL_DIR}/dbac"

echo "Installed dbac ${VERSION} to ${INSTALL_DIR}/dbac"

case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
        ;;
    *)
        echo "Note: add ${INSTALL_DIR} to your PATH, e.g.:"
        echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
        ;;
esac
