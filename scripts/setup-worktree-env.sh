#!/usr/bin/env bash
set -euo pipefail

action="${1:-allocate}"
[[ $# -le 1 && ( "$action" == allocate || "$action" == release ) ]] || {
  echo 'Usage: setup-worktree-env.sh [allocate|release]' >&2
  exit 2
}
[[ "$(uname -s)" == Linux && "$(uname -m)" == aarch64 ]] || {
  echo 'Worktree allocation requires the isolated ARM64 Linux guest.' >&2
  exit 2
}

revision=b5f716904e215122d358fe653e1c8c3c336e5511
expected=81e0192f59e036e04ad143f0a73ef994786943936884f8a89be5c2fd766fe0f1
directory="${ORCA_HARNESS_ROOT:-$HOME/.local/share/agent-harness/$revision}"
allocator="$directory/worktree_env.py"
[[ -f "$allocator" && ! -L "$allocator" ]] || {
  echo "Install the reviewed allocator from runner-infra commit $revision in the guest." >&2
  exit 2
}
if ! printf '%s  %s\n' "$expected" "$allocator" | sha256sum --check --status -; then
  echo 'Reviewed allocator checksum mismatch; restore the pinned source before setup.' >&2
  exit 2
fi

exec python3 -I "$allocator" "$action" --worktree "$PWD" \
  --state-dir "${ORCA_WORKTREE_STATE_DIR:-$HOME/.local/state/orca/worktree-env}"
