#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 0 ]] || { echo 'Usage: tera-orbstack-ssh.sh' >&2; exit 2; }
[[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]] || {
  echo 'SSH recipe creation requires the macOS ARM64 coordinator.' >&2; exit 2;
}
revision=b4ced88461f920caa72392fa179b1d23161676a2
directory="$HOME/.orca/scripts/env/$revision"
for name in create.sh ssh_environment.py; do
  [[ -d "$directory" && ! -L "$directory" && -f "$directory/$name" && ! -L "$directory/$name" ]] || {
    echo "Install the reviewed SSH helper from runner-infra commit $revision on the coordinator." >&2
    exit 2
  }
done
if ! {
  printf '%s  %s\n' a2c3dd4a1c5677d85331aecd379f7a17949ea429867f5c82fa8d18537ea12374 "$directory/create.sh"
  printf '%s  %s\n' a97cbfe3fa97dea2de6e1ee45e7b5b42f417f5e8d321a999a4769d299c49cd52 "$directory/ssh_environment.py"
} | shasum -a 256 --check --status; then
  echo 'Reviewed SSH helper checksum mismatch; restore the pinned source before connecting.' >&2
  exit 2
fi
exec bash "$directory/create.sh"
