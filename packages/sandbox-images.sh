#!/usr/bin/env bash
# The image of one dataset family (Dokumentasi.md section 8.1) and the determinism check of
# section 8.8.
#
#   packages/sandbox-images.sh --family FAMILY [--tag TAG] [--push] [--registry REGISTRY]
#
# The script builds the image of the family for `linux/amd64`, pushes it by digest when
# `--push` is given, and then proves that the image is deterministic: two fresh containers
# of the same image run the same probe query and report the same buffers and the same cost
# (section 8.1, the evidence of 2026-12-12). A difference fails the script.
#
# The probe of every family is in `packages/determinism/<family>.sql`. The probe reads one
# table of the family, so the buffers of the plan are the size of that table.

set -euo pipefail

FAMILY=""
TAG="local"
PUSH="false"
PLATFORM="linux/amd64"
REGISTRY="ghcr.io/maziazi-labs"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

usage() {
  echo "usage: packages/sandbox-images.sh --family FAMILY [--tag TAG] [--push] [--registry REGISTRY] [--platform PLATFORM]" >&2
  exit 2
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --family) FAMILY="${2:-}"; shift 2 ;;
    --tag) TAG="${2:-}"; shift 2 ;;
    --registry) REGISTRY="${2:-}"; shift 2 ;;
    --platform) PLATFORM="${2:-}"; shift 2 ;;
    --push) PUSH="true"; shift ;;
    -h|--help) usage ;;
    *) echo "sandbox-images: unknown option: $1" >&2; usage ;;
  esac
done

[ -n "$FAMILY" ] || usage

case "$FAMILY" in
  tpch|job|audit|django) ;;
  *) echo "sandbox-images: unknown family: $FAMILY" >&2; exit 1 ;;
esac

PROBE="$ROOT/packages/determinism/$FAMILY.sql"
[ -f "$PROBE" ] || { echo "sandbox-images: the probe is missing: $PROBE" >&2; exit 1; }

IMAGE="$REGISTRY/tera-subnet-sandbox-$FAMILY"
DOCKERFILE="$ROOT/deploy/sandbox/Dockerfile.template"

# The flags of the container (section 8.1) and the settings of the database (section 8.2).
CONTAINER_FLAGS=(
  --network=none
  --cpus=1
  --memory=1g
  --memory-swap=1g
  --pids-limit=256
  --cap-drop=ALL
  --security-opt=no-new-privileges
  --tmpfs "/tmp:rw,size=256m"
  --tmpfs "/var/run/postgresql:rw,mode=1777"
)

SETTINGS=(
  max_parallel_workers_per_gather=0
  jit=off
  autovacuum=off
  fsync=off
  timezone=UTC
  shared_buffers=256MB
  work_mem=64MB
  random_page_cost=1.1
  effective_cache_size=768MB
  temp_file_limit=1GB
  lock_timeout=1s
  idle_in_transaction_session_timeout=10s
  track_io_timing=off
  default_statistics_target=10000
)

# The settings are written on the command line of the container (section 8.2).
SETTINGS_ARGS=()
for setting in "${SETTINGS[@]}"; do
  SETTINGS_ARGS+=(-c "$setting")
done

build_arguments=(
  --platform "$PLATFORM"
  --build-arg "FAMILY=$FAMILY"
  --file "$DOCKERFILE"
  --tag "$IMAGE:$TAG"
)

METADATA="$(mktemp)"
if [ "$PUSH" = "true" ]; then
  build_arguments+=(--push --metadata-file "$METADATA")
else
  # Without a push, the image has to be loaded into the local store: the check below
  # starts a container from it.
  build_arguments+=(--load)
fi

echo "build: $IMAGE:$TAG ($PLATFORM)"
docker buildx build "${build_arguments[@]}" "$ROOT/deploy/"

DIGEST=""
if [ "$PUSH" = "true" ]; then
  DIGEST="$(jq -r '."containerimage.digest" // empty' "$METADATA")"
  [ -n "$DIGEST" ] || { echo "sandbox-images: the build did not report a digest" >&2; exit 1; }
  echo "digest: $DIGEST"
  docker pull "$IMAGE@$DIGEST" >/dev/null
  REFERENCE="$IMAGE@$DIGEST"
else
  REFERENCE="$IMAGE:$TAG"
fi

# The probe of one container: the plan of the probe query as JSON.
probe() {
  local name="$1"
  docker run -d --rm --name "$name" "${CONTAINER_FLAGS[@]}" \
    "$REFERENCE" postgres -c listen_addresses= -c unix_socket_directories=/var/run/postgresql \
    "${SETTINGS_ARGS[@]}" >/dev/null
  local waited=0
  until docker exec "$name" pg_isready -U reader -d main >/dev/null 2>&1; do
    waited=$((waited + 1))
    if [ "$waited" -gt 60 ]; then
      docker rm -f "$name" >/dev/null 2>&1 || true
      echo "sandbox-images: the container did not answer in sixty seconds" >&2
      exit 1
    fi
    sleep 1
  done
  docker exec -i "$name" psql -X -A -t -U reader -d main -f - < "$PROBE"
  docker rm -f "$name" >/dev/null
}

# The two counters of the plan that the evidence of section 8.1 compares: the buffers that
# the plan reads from the shared buffers and from the disk, and the cost of the plan.
counters() {
  jq -r '[
      .. | objects | select(has("Node Type"))
    ] as $nodes
    | ([$nodes[] | (."Shared Hit Blocks" // 0) + (."Shared Read Blocks" // 0)] | add) as $blocks
    | ([$nodes[] | ."Total Cost" // 0] | add) as $cost
    | "\($blocks) \($cost)"'
}

FIRST="$(probe "tera-determinism-1" | counters)" || exit 1
SECOND="$(probe "tera-determinism-2" | counters)" || exit 1

FIRST_BLOCKS="${FIRST%% *}"
FIRST_COST="${FIRST##* }"
SECOND_BLOCKS="${SECOND%% *}"
SECOND_COST="${SECOND##* }"

echo "determinism: family $FAMILY, first $FIRST_BLOCKS blocks and cost $FIRST_COST"
echo "determinism: family $FAMILY, second $SECOND_BLOCKS blocks and cost $SECOND_COST"

if [ "$FIRST_BLOCKS" != "$SECOND_BLOCKS" ] || [ "$FIRST_COST" != "$SECOND_COST" ]; then
  echo "sandbox-images: the image is not deterministic: two containers disagree" >&2
  exit 1
fi

echo "determinism: family $FAMILY, two containers agree on $FIRST_BLOCKS blocks and cost $FIRST_COST"
