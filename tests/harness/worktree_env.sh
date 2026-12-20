#!/usr/bin/env bash
set -euo pipefail
# Fixture Git commands must not inherit a caller's push-hook repository.
unset GIT_DIR GIT_WORK_TREE GIT_COMMON_DIR GIT_INDEX_FILE
repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
wrapper="$repository/scripts/setup-worktree-env.sh"
allocator="${1:?Pass the reviewed external worktree_env.py path}"
test_root="$(mktemp -d -t tera-harness-env.XXXXXXXX)"
trap 'rm -rf -- "$test_root"' EXIT
export ORCA_HARNESS_ROOT="$(cd "$(dirname "$allocator")" && pwd)"
export ORCA_WORKTREE_STATE_DIR="$test_root/state"

git init -q "$test_root/main"
git -C "$test_root/main" -c user.name=Fixture -c user.email=fixture@example.invalid \
  -c commit.gpgsign=false commit -q --allow-empty -m fixture
git -C "$test_root/main" worktree add --detach -q "$test_root/linked"

(cd "$test_root/main" && bash "$wrapper" allocate) > "$test_root/first.json"
(cd "$test_root/main" && bash "$wrapper" allocate) > "$test_root/repeat.json"
cmp "$test_root/first.json" "$test_root/repeat.json"
source "$test_root/main/.env.worktree"
first_port="$PORT"
first_database="$TEST_DATABASE_NAME"
(cd "$test_root/linked" && bash "$wrapper" allocate) > "$test_root/linked.json"
source "$test_root/linked/.env.worktree"
[[ "$PORT" != "$first_port" && "$TEST_DATABASE_NAME" != "$first_database" ]]

expect_refusal() {
  expected_message="$1"
  shift
  set +e
  "$@" > "$test_root/refusal.log" 2>&1
  status=$?
  set -e
  [[ "$status" == 2 ]] || { cat "$test_root/refusal.log" >&2; return 1; }
  grep -Fq "$expected_message" "$test_root/refusal.log" || {
    cat "$test_root/refusal.log" >&2
    return 1
  }
}

cp "$test_root/main/.env.worktree" "$test_root/original.env"
printf 'MANUAL=preserve\n' > "$test_root/main/.env.worktree"
(cd "$test_root/main" && expect_refusal 'Refusing manual or edited .env.worktree' bash "$wrapper" allocate)
[[ "$(cat "$test_root/main/.env.worktree")" == MANUAL=preserve ]]
cp "$test_root/original.env" "$test_root/main/.env.worktree"

mkdir "$test_root/tampered" "$test_root/bin" "$test_root/symlink"
cp "$allocator" "$test_root/tampered/worktree_env.py"
printf '\n# source drift\n' >> "$test_root/tampered/worktree_env.py"
(cd "$test_root/main" && expect_refusal 'Reviewed allocator checksum mismatch' env ORCA_HARNESS_ROOT="$test_root/tampered" bash "$wrapper" allocate)
cmp "$test_root/original.env" "$test_root/main/.env.worktree"
(cd "$test_root/main" && expect_refusal 'Install the reviewed allocator' env ORCA_HARNESS_ROOT="$test_root/missing" bash "$wrapper" allocate)
ln -s "$allocator" "$test_root/symlink/worktree_env.py"
(cd "$test_root/main" && expect_refusal 'Install the reviewed allocator' env ORCA_HARNESS_ROOT="$test_root/symlink" bash "$wrapper" allocate)
printf '#!/bin/sh\necho Darwin\n' > "$test_root/bin/uname"
chmod +x "$test_root/bin/uname"
(cd "$test_root/main" && expect_refusal 'Worktree allocation requires' env PATH="$test_root/bin:$PATH" bash "$wrapper" allocate)
(cd "$test_root/main" && expect_refusal 'Usage: setup-worktree-env.sh' bash "$wrapper" destroy)
(cd "$test_root/main" && expect_refusal 'Usage: setup-worktree-env.sh' bash "$wrapper" allocate extra)

(cd "$test_root/main" && bash "$wrapper" release) > "$test_root/release.json"
(cd "$test_root/linked" && bash "$wrapper" release) > "$test_root/release-linked.json"
[[ ! -e "$test_root/main/.env.worktree" && ! -e "$test_root/linked/.env.worktree" ]]
git -C "$repository" check-ignore --no-index .env.worktree >/dev/null
echo 'worktree-env acceptance: repeat, linked isolation, manual file, drift, missing/symlink helper, host refusal, wrapper action guard, cleanup, ignore: passed'
