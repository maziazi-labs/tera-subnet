#!/usr/bin/env bash
# The three release tarballs of V-12 and their SHA-256 files.
#
#   packages/build-release-assets.sh --bin-dir DIR --out-dir DIR [--lock-file PATH]
#
# The names of the assets are fixed by V-12:
#
#   tera-validator-x86_64-unknown-linux-gnu.tar.gz
#   tera-miner-x86_64-unknown-linux-gnu.tar.gz
#   tera-finops-x86_64-unknown-linux-gnu.tar.gz
#
# and every tarball carries a `.sha256` file next to it. The tarball of the validator
# carries `lock.json` (section 8.8): a validator and its lock are one artifact.
#
# The script never names a file after the version of the repository: release-please owns
# the version (V-3), and the name of a tarball carries the target triple instead.

set -euo pipefail

TARGET="x86_64-unknown-linux-gnu"
BIN_DIR=""
OUT_DIR=""
LOCK_FILE=""

usage() {
  echo "usage: packages/build-release-assets.sh --bin-dir DIR --out-dir DIR [--lock-file PATH]" >&2
  exit 2
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --bin-dir) BIN_DIR="${2:-}"; shift 2 ;;
    --out-dir) OUT_DIR="${2:-}"; shift 2 ;;
    --lock-file) LOCK_FILE="${2:-}"; shift 2 ;;
    -h|--help) usage ;;
    *) echo "build-release-assets: unknown option: $1" >&2; usage ;;
  esac
done

[ -n "$BIN_DIR" ] && [ -n "$OUT_DIR" ] || usage
[ -d "$BIN_DIR" ] || { echo "build-release-assets: no such directory: $BIN_DIR" >&2; exit 1; }

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LICENSE="$ROOT/LICENSE"

# The lock of the tasks is the file of section 8.8. It is written by `tera-finops lock-task`
# and it is part of the release, so the tarball of the validator carries it.
if [ -z "$LOCK_FILE" ]; then
  LOCK_FILE="$ROOT/crates/tera-tasks/lock.json"
fi

assemble() {
  # assemble <binary> <extra file or empty>
  local binary="$1" extra="${2:-}"
  local asset="$binary-$TARGET.tar.gz"
  local staging
  staging="$(mktemp -d)"
  mkdir -p "$staging/$asset"
  cp "$BIN_DIR/$binary" "$staging/$asset/$binary"
  chmod 0755 "$staging/$asset/$binary"
  cp "$LICENSE" "$staging/$asset/LICENSE"
  if [ -n "$extra" ]; then
    cp "$extra" "$staging/$asset/lock.json"
  fi
  tar -czf "$OUT_DIR/$asset" -C "$staging" "$asset"
  rm -rf "$staging"
  ( cd "$OUT_DIR" && sha256sum "$asset" > "$asset.sha256" )
  echo "asset: $asset"
}

for binary in tera-validator tera-miner tera-finops; do
  if [ ! -f "$BIN_DIR/$binary" ]; then
    echo "build-release-assets: the binary is missing: $BIN_DIR/$binary" >&2
    exit 1
  fi
done

if [ ! -f "$LOCK_FILE" ]; then
  echo "build-release-assets: the lock of the tasks is missing: $LOCK_FILE" >&2
  exit 1
fi

assemble tera-validator "$LOCK_FILE"
assemble tera-miner ""
assemble tera-finops ""

ls -1 "$OUT_DIR"
