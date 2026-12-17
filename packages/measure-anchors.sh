#!/usr/bin/env bash
# The measurement of the anchors of the tasks and the lock of the tasks
# (Dokumentasi.md sections 8.5 and 8.8).
#
#   packages/measure-anchors.sh --out DIR --image FAMILY=REFERENCE@sha256:DIGEST ... \
#     [--task ID ...] [--sample-sets N] [--allow-arch-mismatch]
#
# The script is the measurement job of section 8.8. It measures the anchor of every task on
# the published images, and it writes `crates/tera-tasks/lock.json` through
# `tera-finops lock-task`, so the rules of section 8.5 are the rules of
# `tera_tasks::lock_task` and not a second copy of them.
#
# The images are pinned by digest. A locally built image has a different digest and is for
# development only (section 8.1), so the script never builds an image: it pulls the four
# digests it is given.
#
# The host must be a native `x86_64` host. The images are `linux/amd64`, and the wall time
# of an emulated run is not the wall time of the lock (section 8.5, R-15), so a measurement
# on another architecture stops unless `--allow-arch-mismatch` says it is a smoke test that
# nobody will commit.
#
# The lock is written only when every task passes the rules: every measurement is first run
# with `lock-task --dry-run`, and the file is written afterwards. A failed rule leaves no
# partial lock behind, and the measured values of the failed task are in the refusal.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT=""
SAMPLES="200"
ALLOW_ARCH="false"
IMAGES=()
TASKS=()

usage() {
  echo "usage: packages/measure-anchors.sh --out DIR --image FAMILY=REFERENCE@sha256:DIGEST ... [--task ID ...] [--sample-sets N] [--allow-arch-mismatch]" >&2
  exit 2
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) OUT="${2:-}"; shift 2 ;;
    --image) IMAGES+=("${2:-}"); shift 2 ;;
    --task) TASKS+=("${2:-}"); shift 2 ;;
    --sample-sets) SAMPLES="${2:-}"; shift 2 ;;
    --allow-arch-mismatch) ALLOW_ARCH="true"; shift ;;
    -h|--help) usage ;;
    *) echo "measure-anchors: unknown option: $1" >&2; usage ;;
  esac
done

[ -n "$OUT" ] || usage
[ "${#IMAGES[@]}" -gt 0 ] || usage

ARCH="$(uname -m)"
if [ "$ARCH" != "x86_64" ]; then
  if [ "$ALLOW_ARCH" != "true" ]; then
    echo "measure-anchors: the host is $ARCH, the images are linux/amd64 (section 8.5, R-15)." >&2
    echo "measure-anchors: run this on a native x86_64 host, or pass --allow-arch-mismatch for a" >&2
    echo "measure-anchors: smoke test whose wall times must never be committed." >&2
    exit 1
  fi
  echo "measure-anchors: WARNING: the host is $ARCH, the numbers are emulated and not the lock" >&2
fi

command -v docker >/dev/null || { echo "measure-anchors: docker is not found" >&2; exit 1; }
command -v jq >/dev/null || { echo "measure-anchors: jq is not found" >&2; exit 1; }

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
MEASUREMENTS="$OUT/measurements"
mkdir -p "$MEASUREMENTS"

# Pull every image by digest, so the tag of a push never decides what is measured.
for pair in "${IMAGES[@]}"; do
  case "$pair" in
    tpch=*@sha256:*|job=*@sha256:*|audit=*@sha256:*|django=*@sha256:*) ;;
    *) echo "measure-anchors: --image takes FAMILY=REFERENCE@sha256:DIGEST, this value is $pair" >&2; exit 1 ;;
  esac
  reference="${pair#*=}"
  echo "measure-anchors: pull $reference"
  docker pull --platform linux/amd64 "$reference" >/dev/null
done

echo "measure-anchors: build the measurement and the lock"
cargo build --release -p xtask -p tera-cli

MEASURE_ARGS=(--out "$MEASUREMENTS" --sample-sets "$SAMPLES")
for pair in "${IMAGES[@]}"; do
  MEASURE_ARGS+=(--image "$pair")
done
for task in ${TASKS[@]+"${TASKS[@]}"}; do
  MEASURE_ARGS+=(--task "$task")
done
if [ "$ALLOW_ARCH" = "true" ]; then
  MEASURE_ARGS+=(--allow-arch-mismatch)
fi

"$ROOT/target/release/xtask" measure-anchors "${MEASURE_ARGS[@]}"

# The tasks of the measurement, in the order of section 8.8. The order of the lock is the
# order of the map of `tera_tasks::lock::TaskLock`, so this list only decides what is run.
ALL_TASKS=(
  tpch_q09_profit_measure
  tpch_q18_large_volume
  job_17a_multi_join
  oss_supabase_audit_filter
  oss_django_orm_pagination
)
if [ "${#TASKS[@]}" -gt 0 ]; then
  ALL_TASKS=("${TASKS[@]}")
fi

# The rules of section 8.5 hold for every task before the lock is written.
echo "measure-anchors: check the rules of section 8.5"
for task in "${ALL_TASKS[@]}"; do
  cargo run --quiet --release -p tera-cli -- lock-task --dry-run "$task" \
    < "$MEASUREMENTS/$task.json"
done

# Every task passed: write the lock from the same measurements.
echo "measure-anchors: write crates/tera-tasks/lock.json"
rm -f "$ROOT/crates/tera-tasks/lock.json"
for task in "${ALL_TASKS[@]}"; do
  cargo run --quiet --release -p tera-cli -- lock-task "$task" \
    < "$MEASUREMENTS/$task.json"
done

# The lock is the file the job `images` of the pipeline reads (section 8.8).
echo "measure-anchors: the lock holds:"
jq -r '.schema_version, (.tasks | keys)' "$ROOT/crates/tera-tasks/lock.json"
for family in $(jq -r '.tasks[].family' "$ROOT/crates/tera-tasks/lock.json" | sort -u); do
  digest="$(jq -r --arg family "$family" \
    '[.tasks[] | select(.family == $family) | .image_digest] | first' \
    "$ROOT/crates/tera-tasks/lock.json")"
  echo "measure-anchors: $family -> $digest"
done
