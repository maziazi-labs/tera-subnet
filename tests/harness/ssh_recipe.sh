#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
wrapper="$root/scripts/orca-vm/tera-orbstack-ssh.sh"
[[ -f "$wrapper" ]] || { echo 'Missing SSH recipe wrapper.' >&2; exit 1; }
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture/home/.orca/scripts/env/b4ced88461f920caa72392fa179b1d23161676a2" "$fixture/bin"
deployment="$fixture/home/.orca/scripts/env/b4ced88461f920caa72392fa179b1d23161676a2"
printf '#!/bin/sh\ncase "$1" in -s) echo Darwin;; -m) echo arm64;; esac\n' > "$fixture/bin/uname"
chmod +x "$fixture/bin/uname"
run() { HOME="$fixture/home" PATH="$fixture/bin:$PATH" bash "$fixture/wrapper.sh" "$@" > "$fixture/out" 2> "$fixture/err"; }
refuse() {
  local message="$1"; shift
  local code=0
  run "$@" || code=$?
  [[ "$code" -eq 2 ]] && grep -Fq "$message" "$fixture/err" || {
    echo "Expected refusal: $message (exit $code)" >&2; cat "$fixture/err" >&2; exit 1;
  }
  [[ ! -s "$fixture/out" ]] || { echo 'Refusal polluted stdout.' >&2; exit 1; }
}
cp "$wrapper" "$fixture/wrapper.sh"
refuse 'Usage:' extra
refuse 'Install the reviewed SSH helper'
printf '#!/bin/sh\nprintf '\''{"schemaVersion":1,"connection":{"type":"ssh","projectRoot":"/fixture/repo"}}\\n'\''\n' > "$deployment/create.sh"
printf '# synthetic fixture, no provider or network\n' > "$deployment/ssh_environment.py"
chmod +x "$deployment/create.sh"
refuse 'Reviewed SSH helper checksum mismatch'

# Substitute fixture digests only in the copied wrapper, never in production.
python3 - "$fixture/wrapper.sh" "$deployment" <<'PY'
import hashlib, pathlib, sys
path, deployment = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
text = path.read_text()
for name, expected in {
    'create.sh': 'a2c3dd4a1c5677d85331aecd379f7a17949ea429867f5c82fa8d18537ea12374',
    'ssh_environment.py': 'a97cbfe3fa97dea2de6e1ee45e7b5b42f417f5e8d321a999a4769d299c49cd52',
}.items():
    assert expected in text
    text = text.replace(expected, hashlib.sha256((deployment/name).read_bytes()).hexdigest())
path.write_text(text)
PY
run
python3 - "$fixture/out" <<'PY'
import json, pathlib, sys
data = json.loads(pathlib.Path(sys.argv[1]).read_text())
assert data['schemaVersion'] == 1 and data['connection']['type'] == 'ssh'
assert data['connection']['projectRoot'] == '/fixture/repo'
PY
for name in create.sh ssh_environment.py; do
  mv "$deployment/$name" "$fixture/saved-$name"
  ln -s "$fixture/saved-$name" "$deployment/$name"
  refuse 'Install the reviewed SSH helper'
  rm "$deployment/$name"
  mv "$fixture/saved-$name" "$deployment/$name"
done
mv "$deployment" "$fixture/saved-deployment"
ln -s "$fixture/saved-deployment" "$deployment"
refuse 'Install the reviewed SSH helper'
rm "$deployment"
mv "$fixture/saved-deployment" "$deployment"
printf '# changed\n' >> "$deployment/ssh_environment.py"
refuse 'Reviewed SSH helper checksum mismatch'
printf '#!/bin/sh\ncase "$1" in -s) echo Linux;; -m) echo aarch64;; esac\n' > "$fixture/bin/uname"
refuse 'SSH recipe creation requires the macOS ARM64 coordinator'
echo 'SSH recipe wrapper acceptance passed.'
