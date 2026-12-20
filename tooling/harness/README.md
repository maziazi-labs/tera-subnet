# Agent worktree environment

The ARM64 Linux adapter prepares development resource identities using the reviewed allocator in `maziazi-labs/runner-infra`. Python source remains outside this repository, in the guest runtime. This adapter does not register an Orca SSH recipe or start an agent.

## Install the reviewed runtime helper

The owner installs `harness/env/worktree_env.py` from runner-infra commit `b5f716904e215122d358fe653e1c8c3c336e5511` at:

```text
$HOME/.local/share/agent-harness/b5f716904e215122d358fe653e1c8c3c336e5511/worktree_env.py
```

Its SHA-256 must be `81e0192f59e036e04ad143f0a73ef994786943936884f8a89be5c2fd766fe0f1`. The adapter checks this value before invoking Python in isolated mode. It refuses a missing, symlink, or changed helper. `ORCA_HARNESS_ROOT` can select another installation directory, but the checksum stays pinned. The runtime requires Linux ARM64, Python 3, Git, and sha256sum.

The helper directory is trusted and owner-managed. The checksum detects source drift; checking the path and executing it are separate reads. Do not update the installed helper while setup runs. This adapter is not a sandbox against another process with the same owner's write access. Stronger process or filesystem isolation is a separate deployment decision.

## Allocate and release

Inside the intended guest worktree:

```bash
bash scripts/setup-worktree-env.sh allocate
git check-ignore --no-index .env.worktree
```

The existing `.env.*` ignore rule already excludes `.env.worktree`. The generated file has mode 0600 and contains `WORKTREE_HASH`, `PORT`, `TEST_DATABASE_NAME`, `REDIS_DB`, and `SQLITE_TEST_PATH`. It uses POSIX shell quoting. It contains no database password or connection URL. An existing manual or edited environment file is rejected.

Assignments share the guest-local ledger at `$HOME/.local/state/orca/worktree-env`. Use one ledger for each managed runtime/service pool. `ORCA_WORKTREE_STATE_DIR` selects a separate ledger for isolated acceptance fixtures; using multiple ledgers for the same services can cause collisions. This ledger is separate from the coordinator's host-only memory and Linear claim databases.

Each worktree receives a distinct 10-port block, PostgreSQL test database name, Redis index, and SQLite test path. The helper checks current port availability when allocating. It does not retain listening sockets, create PostgreSQL databases, or provision Redis. Redis must use a dedicated instance before consuming these indexes. Configure database access separately with the intended operator credentials.

Applications must consume the generated values explicitly. For the web development server:

```bash
set -a
source .env.worktree
set +a
npm --prefix web run dev -- --host 127.0.0.1 --port "$PORT"
```

Stop services before releasing an assignment:

```bash
bash scripts/setup-worktree-env.sh release
```

Release removes the matching generated environment file and allocation record. Test database data remains intact. Busy ports, including conservative TIME_WAIT conflicts, can delay release; retry after the OS releases them. There is no automatic TTL cleanup. For a deleted worktree, invoke the external allocator's release command with its recorded absolute path. If a non-Git directory remains at that path, preserve it by moving it aside before retrying.

## Acceptance and rollout

Run the real linked-worktree acceptance suite inside the Linux guest:

```bash
bash tests/harness/worktree_env.sh "$HOME/.local/share/agent-harness/b5f716904e215122d358fe653e1c8c3c336e5511/worktree_env.py"
```

It checks repeated setup, distinct linked-worktree resources, preserved manual files, source drift, missing/symlink helper, host refusal, wrapper-specific invalid-action messages, cleanup, and Git ignore coverage. The fixture has its own temporary ledger and removes only its temporary files. This owner-local guide stays under tooling, outside the portal's documentation collection.

SSH recipe registration, automatic Orca setup, provider authentication, fail-closed worker hooks, and one live worker task are separate rollout gates. This adapter alone is not evidence that those gates pass. The existing `make verify` and pre-push hook remain the product verification path.
