# Testnet runbook

How an operator runs a miner or a validator of `tera-subnet` on the Bittensor testnet (`test`),
from the assets of a release to the first round.

The rules of this document come from `Dokumentasi.md` sections 8.8, 12.6, and 12.7 (V-12), from
`docs/FINDINGS.md` (2026-12-14), and from `docs/SCALING_HOSTING.md`. The three miners and the
validator of the demo window run on free tiers, so every step below is written for a host with
one gigabyte of memory.

## 1. What a release gives you

Every release of the repository publishes the assets and the images of V-12:

| Asset | What it is |
| --- | --- |
| `tera-validator-x86_64-unknown-linux-gnu.tar.gz` | the validator binary, the lock of the tasks (`lock.json`), and the licence |
| `tera-miner-x86_64-unknown-linux-gnu.tar.gz` | the miner binary and the licence |
| `tera-finops-x86_64-unknown-linux-gnu.tar.gz` | the command line of the FinOps tools and the licence |
| `tera_sidecar-<version>-py3-none-any.whl` | the wheel of the sidecar |
| `<asset>.sha256` | the checksum of the asset next to it |

and the images:

| Image | What it is |
| --- | --- |
| `ghcr.io/maziazi-labs/tera-subnet:<version>` | the runtime image: the three binaries and the sidecar |
| `ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>:<version>` | the image of a dataset family (`tpch`, `job`, `audit`, `django`) |

The binaries are built for `x86_64-unknown-linux-gnu` and the images are built for `linux/amd64`.
An `arm64` host runs the same binaries under emulation, or the validator runs on the laptop with
the `arm64` lock (section 4).

Check every asset before it is unpacked:

```bash
sha256sum --check tera-validator-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum --check tera_sidecar-0.4.0-py3-none-any.whl.sha256
```

## 2. The host of a miner (one gigabyte of memory)

The demo miners run on two Oracle Cloud Always Free `VM.Standard.E2.1.Micro` machines and on one
Azure Free `B2ats_v2` machine. Each of them has one gigabyte of memory, and the sidecar of the
SDK needs between 200 and 420 megabytes of resident memory when it synchronises the metagraph.
Three steps keep the host alive.

### 2.1 The swapfile

A host without swap is killed by the out-of-memory killer during a metagraph sync.

```bash
sudo fallocate -l 2G /swapfile
sudo chmod 600 /swapfile
sudo mkswap /swapfile
sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
free -m
```

### 2.2 The prebuilt wheel in a virtual environment

The wheel of the release is installed into a virtual environment. `uv run` is never used in
production: it keeps a second copy of the environment and adds about 50 megabytes to the
resident memory of the host.

```bash
sudo apt-get install -y python3.12 python3.12-venv
sudo python3.12 -m venv /opt/tera-venv
sudo /opt/tera-venv/bin/pip install --no-cache-dir tera_sidecar-0.4.0-py3-none-any.whl
/opt/tera-venv/bin/python -c "import tera_sidecar; print(tera_sidecar.__name__)"
```

### 2.3 The systemd units

The sidecar and the miner are two services, and the memory of the sidecar is capped below the
memory of the host.

`/etc/systemd/system/tera-sidecar.service`:

```ini
[Unit]
Description=The sidecar of tera-subnet
After=network-online.target

[Service]
Type=simple
User=tera
Group=tera
Environment=PGFIN_RUNTIME_DIR=/var/run/tera
Environment=PGFIN_NETWORK=test
Environment=PGFIN_WALLET_NAME=miner
Environment=PGFIN_HOTKEY=default
Environment=PGFIN_WALLET_PATH=/var/lib/tera/wallets
Environment=BT_WALLET_PASSWORD_FILE=/etc/tera/wallet-password
ExecStart=/opt/tera-venv/bin/python -m tera_sidecar
MemoryHigh=650M
MemoryMax=750M
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

`/etc/systemd/system/tera-miner.service`:

```ini
[Unit]
Description=The miner of tera-subnet
After=tera-sidecar.service
Requires=tera-sidecar.service

[Service]
Type=simple
User=tera
Group=tera
Environment=PGFIN_RUNTIME_DIR=/var/run/tera
Environment=PGFIN_NETWORK=test
Environment=PGFIN_NETUID=1
Environment=PGFIN_STRATEGY=echo
Environment=PGFIN_BIND=0.0.0.0
Environment=PGFIN_PORT=8091
Environment=PGFIN_MINER_IP=<the public IP of the host>
ExecStart=/usr/local/bin/tera-miner
MemoryHigh=200M
MemoryMax=250M
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now tera-sidecar tera-miner
systemctl status tera-sidecar tera-miner --no-pager
```

The miner publishes its axon on the chain with `btcli tx serve-axon`, and the validator reaches
it on the public IP of the host and the port 8091.

## 3. The host of the validator

The validator needs more memory than a miner, because it opens one PostgreSQL container per
candidate. It runs on the laptop of the owner (`arm64`, Docker with four CPUs and six gigabytes)
during the demo window, and it moves to a cloud host without a change of the code.

```bash
tar -xzf tera-validator-x86_64-unknown-linux-gnu.tar.gz
sudo install -m 0755 tera-validator-x86_64-unknown-linux-gnu/tera-validator /usr/local/bin/
sudo install -m 0644 tera-validator-x86_64-unknown-linux-gnu/lock.json /var/lib/tera/lock.json
```

The validator reads its settings from the environment (section 6.9 of `Dokumentasi.md`):

```bash
export PGFIN_NETWORK=test
export PGFIN_NETUID=1
export PGFIN_RUNTIME_DIR=/var/run/tera
export PGFIN_STORE_DIR=/var/lib/tera/state
export PGFIN_LOCK_FILE=/var/lib/tera/lock.json
```

### 3.1 The state directory is persistent

`PGFIN_STORE_DIR` holds `ema.json`, `champions/<task_id>.json`, and `rounds/<round_id>.json`. It
is the memory of the validator across the rounds, and the champion copies decide the trust of the
next rounds. It lives on a disk of the host, never on the storage of a container and never on the
disk of the operating system that is thrown away.

```bash
sudo install -d -o tera -g tera /var/lib/tera/state
sudo install -d -o tera -g tera /var/run/tera
```

### 3.2 The portable environment file

The environment of the validator is one file, `.env`, and the difference between a laptop and a
cloud host is two lines:

```
PGFIN_LOCK_FILE=lock.arm64.json
PGFIN_SANDBOX_IMAGE=ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch@sha256:<the digest of the arm64 image>
```

On an `x86_64` host the same two lines carry the file and the digest of the `x86_64` lock. The
validator refuses to start when the architecture of the lock differs from the architecture of the
host, unless it is started with `--allow-arch-mismatch`, which is for development only.

## 4. The cutover from the laptop to a cloud host

The state of the validator moves with `rsync`, and the service restarts on the other host.

```bash
# 1. Stop the validator after the round that is running has written its files.
# 2. Copy the state, the wallets, and the environment file.
rsync -avz "$HOME/tera-state/" "<user>@<cloud-ip>:/var/lib/tera/state/"
rsync -avz "$HOME/.bittensor/wallets/" "<user>@<cloud-ip>:/var/lib/tera/wallets/"
rsync -avz "$HOME/.env" "<user>@<cloud-ip>:/var/lib/tera/.env"
# 3. Check the clock, the architecture, and the memory of the new host.
ssh "<user>@<cloud-ip>" "timedatectl status && uname -m && free -m && docker --version"
# 4. Start the services and read the first round record.
ssh "<user>@<cloud-ip>" "systemctl status tera-sidecar tera-validator --no-pager"
```

Two hosts keep the demo window running at no cost:

| Host | Shape | Role |
| --- | --- | --- |
| Oracle Cloud Always Free `VM.Standard.A1.Flex` | `arm64`, 2 OCPUs, 12 GB of memory, 50 GB of boot volume | the validator, the same `arm64` lock as the laptop, no change of the state |
| Oracle Cloud Always Free `VM.Standard.E2.1.Micro` (two machines) | `x86_64`, 1 GB of memory | the miners 1 and 2 |
| Azure Free `B2ats_v2` | `x86_64`, 1 GB of memory | the miner 3 |

The Google Cloud `e2-micro` machine is the fallback of the third miner during the 90-day trial:
an external IPv4 address on that shape is billed after the trial, so the Azure machine is the
first choice.

## 5. The sandbox images

The validator pulls the image of every family by digest, and the digests are the ones of the
lock of the tasks. The images are published by the workflow `sandbox-images`, and the release
only re-tags them; nothing is measured after the release.

```bash
docker pull ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch:<version>
docker manifest inspect ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch:<version>
```

The validator opens one container per candidate with no network, one CPU, one gigabyte of
memory, and no capability. The image is never rebuilt by an operator.

## 6. The chain hyperparameters

The owner sets the hyperparameters of the subnet on the Bittensor testnet (`test`) before the
first round, and reads them again after every release that raises `SCORING_VERSION`.

```bash
NETUID=1
btcli query subnet-hyperparameters --netuid "$NETUID" -n test --json \
  | jq -r '[ .. | objects | select(has("min_allowed_weights")) | .["min_allowed_weights"] ] | .[0] // empty'
```

| Hyperparameter | The value of the demo window | Why |
| --- | --- | --- |
| `commit_reveal_weights_enabled` | `true` | the chain refuses the weights of a validator that does not reveal them |
| `min_allowed_weights` | `1` | the weight vector of a round with three miners holds three entries, and the chain refuses a vector that is shorter than this value |
| `weights_version` | the current `SCORING_VERSION` (5) | the chain refuses a key that is lower than the stored one, and the validator refuses to start when the chain value is higher than its own |

```bash
btcli tx set-hyperparameter --netuid "$NETUID" --name commit_reveal_weights_enabled --value true -n test -w <the owner wallet>
btcli tx set-hyperparameter --netuid "$NETUID" --name min_allowed_weights --value 1 -n test -w <the owner wallet>
btcli tx set-hyperparameter --netuid "$NETUID" --name weights_version --value 5 -n test -w <the owner wallet>
```

The wallet password is read by the SDK from `BT_WALLET_PASSWORD_FILE` only. It never appears in
a unit file, in a shell history, or in a log.

## 7. The check of an installation

```bash
systemctl status tera-sidecar tera-validator --no-pager
journalctl -u tera-validator -n 50 --no-pager
ls -l "$PGFIN_STORE_DIR"
docker images | grep tera-subnet-sandbox
```

The validator prints the network, the netuid, and the scoring version when it starts, and it
refuses to start when the chain would refuse its weights. The round records of the store are the
evidence that a round ended.
