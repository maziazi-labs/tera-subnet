#!/usr/bin/env bash
# The wheel of the sidecar (V-12).
#
#   packages/build-wheel.sh --out-dir DIR
#
# The name of the asset is fixed by V-12: `tera_sidecar-<version>-py3-none-any.whl`, where
# the version is the version of the sidecar in `sidecar/pyproject.toml`. release-please owns
# that version (V-3), so the script reads it and never writes it.
#
# The wheel is built with `uv`, the tool of the `sidecar` job of the pipeline, and it is
# built from the source of the repository, not from a wheel of PyPI.

set -euo pipefail

OUT_DIR=""
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

usage() {
  echo "usage: packages/build-wheel.sh --out-dir DIR" >&2
  exit 2
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --out-dir) OUT_DIR="${2:-}"; shift 2 ;;
    -h|--help) usage ;;
    *) echo "build-wheel: unknown option: $1" >&2; usage ;;
  esac
done

[ -n "$OUT_DIR" ] || usage

if ! command -v uv >/dev/null 2>&1; then
  echo "build-wheel: uv is not installed (the pipeline installs it with setup-uv)" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/sidecar/pyproject.toml" | head -n 1)"
if [ -z "$VERSION" ]; then
  echo "build-wheel: the version of the sidecar is missing in sidecar/pyproject.toml" >&2
  exit 1
fi

uv build --wheel --out-dir "$OUT_DIR" "$ROOT/sidecar"

EXPECTED="tera_sidecar-${VERSION}-py3-none-any.whl"
if [ ! -f "$OUT_DIR/$EXPECTED" ]; then
  echo "build-wheel: the wheel is not the wheel of V-12: $EXPECTED is missing in $OUT_DIR" >&2
  ls -1 "$OUT_DIR" >&2
  exit 1
fi

( cd "$OUT_DIR" && sha256sum "$EXPECTED" > "$EXPECTED.sha256" )
echo "asset: $EXPECTED"
