#!/usr/bin/env bash
# Build a release dbac binary for a target triple, bundle it with docs into a
# .tar.gz archive under dist/, and generate a matching .sha256 checksum file.
#
# Example usage:
#   ./scripts/package-release.sh v0.1.0 x86_64-unknown-linux-gnu

set -euo pipefail

if [ "$#" -ne 2 ]; then
    echo "Usage: $0 <version> <target>" >&2
    exit 1
fi

VERSION="$1"
TARGET="$2"

cd "$(dirname "$0")/.."

cargo build --release --locked --target "$TARGET"

ARCHIVE_BASENAME="dbac-${VERSION}-${TARGET}"
DIST_DIR="dist"
STAGING_DIR="${DIST_DIR}/.staging/${ARCHIVE_BASENAME}"
ARCHIVE_FILE="${ARCHIVE_BASENAME}.tar.gz"
CHECKSUM_FILE="${ARCHIVE_FILE}.sha256"

rm -rf "$STAGING_DIR"
mkdir -p "$STAGING_DIR" "$DIST_DIR"

cp "target/${TARGET}/release/dbac" "$STAGING_DIR/"
cp "README.md" "$STAGING_DIR/"
cp "docs/ai-guide.md" "$STAGING_DIR/"
if [ -f "LICENSE" ]; then
    cp "LICENSE" "$STAGING_DIR/"
fi

tar -czf "${DIST_DIR}/${ARCHIVE_FILE}" -C "${DIST_DIR}/.staging" "$ARCHIVE_BASENAME"

if command -v sha256sum >/dev/null 2>&1; then
    (cd "$DIST_DIR" && sha256sum "$ARCHIVE_FILE" > "$CHECKSUM_FILE")
elif command -v shasum >/dev/null 2>&1; then
    (cd "$DIST_DIR" && shasum -a 256 "$ARCHIVE_FILE" > "$CHECKSUM_FILE")
else
    echo "Error: neither sha256sum nor shasum found on PATH" >&2
    exit 1
fi

rm -rf "${DIST_DIR}/.staging"

echo "Created ${DIST_DIR}/${ARCHIVE_FILE}"
echo "Created ${DIST_DIR}/${CHECKSUM_FILE}"
