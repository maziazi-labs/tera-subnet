# Agent worktree environment

The ARM64 Linux adapter prepares development resource identities using the reviewed allocator in `maziazi-labs/runner-infra`. Python source remains outside this repository, in the guest runtime. The root `orca.yaml` defines a persistent OrbStack SSH recipe and invokes allocation as worktree setup. It does not start an agent.

## Coordinator recipe and tracker mapping

`tera-orbstack-ssh` runs on the macOS ARM64 coordinator. Its wrapper verifies both deployed files from runner-infra commit `b4ced88461f920caa72392fa179b1d23161676a2`, then invokes the reviewed create helper. Install `create.sh`, `ssh_environment.py` and owner-managed `orbstack.local.json` under `$HOME/.orca/scripts/env/<commit>/`. The optional `ORCA_ORBSTACK_CONFIG` selects an owner-managed config. No credentials belong in that config. The wrapper refuses missing, symlinked or drifted source, with stdout reserved for the helper's SSH JSON.

The deployment directory is trusted and owner-managed. Hash verification and execution are separate reads, not a sandbox against a process with the same write access. Do not update the helper while create runs. The reviewed helper probes the selected isolated guest, validates the SSH target and repository root, and disables SSH agent forwarding and desktop SSH config. It does not install tools or authenticate providers.

`destroy: none` is intentional: linked worktrees share the persistent project VM, whose lifecycle belongs to the owner. Sleeping or deleting an Orca workspace must not delete that VM. The recipe passes only ORCA_ORBSTACK_CONFIG plus Orca's standard runtime variables. It does not pass host provider/GitHub tokens. Orca's composer reads recipes from the primary checkout; a branch-only static doctor pass does not make the picker available there. Synchronize the primary checkout after human merge.

The global setup command is guest-only. Local coordinator development worktrees use `--setup skip`; do not run an allocator on the host. Guest setup allocates resource identities, not databases, hooks, credentials or worker permissions. It must not be treated as authorization for unrestricted workers.

`.linear.toml` records the verified MAZIAZI LABS workspace, MZL team and immutable Tera Subnet project ID. The project display name is `Tera Subnet`; the repository remains `maziazi-labs/tera-subnet`. The host guard verifies these IDs against live tracker data. The mapping alone grants no worker access. Existing CONTRIBUTING.md protections remain authoritative.

Coordinator checks:

```bash
bash tests/harness/ssh_recipe.sh
orca vm recipe doctor tera-orbstack-ssh --repo-path "$PWD" --json
```

The acceptance suite uses synthetic helper digests only in its temporary wrapper copy, without a provider/network call. Separately probe the production wrapper against the exact deployed helper and verify the emitted SSH target. The static doctor's destroy:none warning is accepted for this persistent VM; live doctor and lifecycle evidence remain separate rollout gates.

## Hand off one Linear issue to a worker

Use the external coordinator guard on macOS when the reviewed runtime and host policy are installed. The policy pins label IDs for one workspace and team. Only a Todo leaf with both `agent` and `tech` qualifies. Any one of `needs:plan-approval`, `needs:baseline-signoff`, or `ci:red` stops admission. The coordinator checks up to eight incoming blockers individually. Each must match the workspace, team, and project and be Done (completed). Other relations or incomplete evidence stop admission.

In Bash, start at the clean primary checkout. Set `GUARD` to the absolute path of the installed `linear_guard.py` and `ISSUE` to the Linear identifier. This example reserves one file. Choose the exact file agreed for the task.

```bash
set -euo pipefail
task=(--repo-dir "$PWD" --issue "${ISSUE:?set ISSUE}" --owner coordinator-tera
      --write-scope tooling/harness/README.md)
python3 -I "${GUARD:?set GUARD}" check "${task[@]}"
python3 -I "$GUARD" claim "${task[@]}"
```

`check` does not reserve a slot. Save the successful claim's `result.lease_id` as `LEASE_ID` in the private task record. Recheck the issue while it is still Todo immediately before launch. If the check fails, stop and account for the reservation. Neither command starts a worker.

Use the guarded guest launcher only in a linked Linux worktree on a task branch at the agreed base. Give it the same exact file scope. Keep tracker access and the lease on the host. Move the issue to In Progress when work starts and to In Review when the PR is open.

An expired lease stays quarantined and still occupies its slot. Verify that the worker and its helpers have stopped, even after a disconnect. Only then release that lease on the host with the original owner.

```bash
python3 -I "$GUARD" release --lease-id "${LEASE_ID:?set LEASE_ID}" \
  --owner coordinator-tera --confirm-worker-stopped
```

Releasing a worker slot does not release the guest worktree resources described below.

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

Verify provider access, the live environment, and worker hooks separately from worktree allocation. The existing `make verify` and pre-push hook remain the product verification path.
