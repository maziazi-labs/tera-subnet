# Portable Hosting and Free-Tier Cloud Scaling Plan

This document specifies how to run `tera-subnet` on a personal laptop during early development and lift-and-shift cleanly to zero-cost cloud VMs (and later mainnet scale) without rewriting code or changing repository contracts.

All cloud free-tier limits below were verified on 2026-12-14 against current 2026 provider documentation and trackers. Always confirm regional capacity and set billing alerts before provisioning.

## 1. Portability contract (zero-refactor laptop to cloud)

To ensure switching from a local `arm64` laptop to a cloud VM takes minutes rather than days, keep all host-specific differences inside three boundaries:

1. **Single mutable state directory (`PGFIN_STORE_DIR`):** Every validator persists `ema.json`, `champions/<task_id>.json`, and `rounds/<round_id>.json` inside one directory (`PGFIN_STORE_DIR`). Migrating a validator between hosts is an atomic stop, `tar`/`rsync` of `PGFIN_STORE_DIR`, and restart. Never place `PGFIN_STORE_DIR` on ephemeral container storage, or validator champion copy filtering will desynchronize and lose `vtrust`.
2. **Architecture-parameterized environment file (`.env`):** Both laptop and cloud hosts run the exact same binaries (`tera-validator` + `tera_sidecar`, or `tera-miner` + `tera_sidecar`) over a local Unix domain socket (`PGFIN_RUNTIME_DIR/sidecar.sock`). Switching between `arm64` and `x86_64` changes only two environment variables:
   - `PGFIN_LOCK_FILE` (`lock.arm64.json` on `arm64` hosts vs. `lock.json` on `x86_64` hosts)
   - `PGFIN_SANDBOX_IMAGE` (pinned `linux/arm64` digest vs. pinned `linux/amd64` digest)
3. **Outbound-only validator networking:** `tera-validator` initiates outbound chain RPC and miner HTTP calls only; it requires zero inbound public ports or DNS changes when moving from home NAT to a cloud VPC. Only `tera-miner` nodes require a reachable public IP and open TCP port (`8091`) published via `btcli tx serve-axon`.

## 2. Verified 2026 zero-cost cloud VM catalog

### A. Always-Free tiers (`$0` permanently, no expiry cliff)

| Provider & Shape | Arch | vCPU & RAM | Disk & Egress | Public IPv4 | Best Role for `tera-subnet` | Key 2026 Catches |
| --- | --- | --- | --- | --- | --- | --- |
| **Oracle Cloud (OCI) `VM.Standard.A1.Flex`** | `arm64` | **2 OCPUs, 12 GB RAM** (1,500 OCPU-h + 9,000 GB-h/mo; reduced from 4 OCPU / 24 GB on 2026-06-15) | Shared **200 GB** total boot+block pool (min 47 GB per VM); **10 TB/mo** egress | Free | **Zero-arch-change Validator lift-and-shift** from Apple Silicon laptop (`12 GB` RAM comfortably runs 2 concurrent PG16 sandboxes) | Home region only; capacity can be tight; idle reclamation if 7-day p95 CPU, network, and memory are all `< 20%` (active 24-min validator rounds prevent idling) |
| **Oracle Cloud (OCI) `VM.Standard.E2.1.Micro` (up to 2 VMs)** | `x86_64` | 1/8 OCPU, **1 GB RAM** each | Shares the 200 GB pool (47 GB boot each); **10 TB/mo** egress | Free (1 per VM) | **Miners #1 and #2** (with 2 GB swapfile + prebuilt `.venv` systemd unit) | 1 GB RAM requires 2 GB swapfile and zero local Docker; idle reclamation if 7-day p95 CPU and network `< 20%` |
| **Google Cloud (GCP) `e2-micro`** | `x86_64` | 2 shared vCPUs (25% sustained), **1 GB RAM** | **30 GB** Standard persistent disk; 1 GB/mo Premium egress (or 200 GiB/mo on Standard network tier) | **Billed ~$3.65/mo** (`$0.005/h` after 1 free hr/mo); external IPv6 is free | Fallback Miner #3 **only during the 90-day `$300` trial** (not truly `$0` afterward if public IPv4 is attached) | Must pick `us-west1`, `us-central1`, or `us-east1`, **Standard** persistent disk (console defaults to paid Balanced), and **Standard** network tier |
| **Cloudflare Workers Static Assets** | Edge | Managed static hosting | Unlimited static asset requests | Free HTTPS | **`web/` Astro + Starlight portal** (`cd-frontend@v1.5.0`) | Already configured in `pipeline.yml` |
| **GitHub Actions (`ubuntu-24.04`)** | `x86_64` | 4 vCPU, 16 GB RAM | Ephemeral runner | Outbound only | CI, `x86_64` determinism check, GHCR builds, and `empirical.yml` | Unlimited `$0` minutes for public repositories |

Note on OCI 200 GB storage budget: `2 x E2.1.Micro` (`47 GB` each) + `1 x Ampere A1` (`50 GB` boot) = **`144 GB <= 200 GB` Always Free limit**, fitting **two `x86_64` miners plus one 12 GB `arm64` validator inside a single `$0` Always Free OCI account**!

### B. Zero-cost time-bounded free tiers (for `x86_64` validator parity or Miner #3 without IPv4 fees)

| Provider & Offer | Arch | Specs Available at `$0` | Window | Best Role for `tera-subnet` | Key 2026 Catches |
| --- | --- | --- | --- | --- | --- |
| **Microsoft Azure Free Account** | `x86_64` & `arm64` | `750 hrs/mo` each of `B2ats_v2` (2 vCPU, 1 GB AMD `x86_64`), `B1s` (1 vCPU, 1 GB `x86_64`), and `B2pts_v2` (2 vCPU, 1 GB `arm64`), plus `$200` 30-day credit | **12 months** (VMs) + 30 days (credit) | **Miner #3 (`B2ats_v2` `x86_64`)** for 12 months at `$0` (avoids GCP IPv4 charge) | Verify free-tier managed disk (`64 GB P6`) and public IP tier; set calendar alert before month 12 |
| **AWS Free Plan (post-2025-07-15 credit model)** | `x86_64` & `arm64` | **`$100` signup + up to `$100` onboarding = `$200` credits** spendable on EC2 (e.g. `t3.medium` 2 vCPU / 4 GB `x86_64` at `~$30/mo` or `t3.large` 2 vCPU / 8 GB) | **6 months** (or until credit exhausted) | **Zero-cost `x86_64` Validator** with 100% `lock.json` parity to CI/GHCR releases | Free Plan stops cleanly at boundary without silent billing unless you upgrade to paid |
| **GCP Free Trial (`$300` credit)** | `x86_64` | Any machine type (e.g. `e2-standard-2` 2 vCPU / 8 GB `x86_64`, `~$50/mo`, covers IPv4 + disk) | **90 days** | Alternative `$0` `x86_64` Validator for the full Dec 14 to Jan 19 launch window | Trial ends after 90 days; set `$0` upgrade guard |

## 3. Progressive 3-stage scaling ladder

### Stage 0: Start on your `arm64` laptop (Today, development & early testnet)

- **Validator:** Runs on your Apple Silicon (`arm64`) laptop with Docker (`4 CPU`, `6 GB`), using `PGFIN_LOCK_FILE=lock.arm64.json`, a `linux/arm64` sandbox image, and `PGFIN_STORE_DIR=$HOME/tera-state`. Record the `arm64` lock deviation in `docs/FINDINGS.md` (`R-26`).
- **3 Demo Miners:** Provisioned early on free cloud VMs with public IPv4 addresses and **3 distinct coldkeys** (`#28`, `#32`):
  - Miner 1 (`index_specialist`): OCI Always Free `VM.Standard.E2.1.Micro` (`x86_64`, 1 GB RAM + 2 GB swap)
  - Miner 2 (`cte_rewrite`): OCI Always Free `VM.Standard.E2.1.Micro` (`x86_64`, 1 GB RAM + 2 GB swap)
  - Miner 3 (`sargable_filter`): Azure Free `B2ats_v2` (`x86_64`, 1 GB RAM + 2 GB swap) or GCP `e2-micro` during `$300` trial
- **Mandatory 1 GB Miner VM setup (prevents `bittensor-core` OOM):**
  1. Create a 2 GB swapfile (`fallocate -l 2G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile`).
  2. Install the prebuilt `tera_sidecar` wheel into `.venv` and invoke `.venv/bin/python -m tera_sidecar` directly under `systemd` with `MemoryHigh=650M` (never `uv run` in production).
  3. Run `tera-miner` with Docker-free `tera-sql` AST self-repair + remote Gemini/Groq free-tier APIs (`#19`).

### Stage 1: 10-minute lift-and-shift to `$0` 24/7 Cloud Validator (Before unattended Dec 23 or judging)

When you want 24/7 uptime without laptop sleep (`R-25`), choose either zero-cost path without touching any code:

- **Path 1A (Zero Architecture Change, `$0` Forever): OCI Ampere A1 Always Free (`arm64`, 2 OCPU, 12 GB RAM)**
  1. Provision 1 `VM.Standard.A1.Flex` (`2 OCPU`, `12 GB RAM`, `50 GB` boot volume) in your OCI home region alongside your two `E2.1.Micro` miners.
  2. Copy `PGFIN_STORE_DIR`, encrypted wallet directory, `.env.validator`, and `lock.arm64.json` via `rsync`.
  3. Pull or load the exact same `linux/arm64` sandbox image and start the `systemd` unit (`tera-validator` + `tera_sidecar`). Zero lockfile change, zero state loss.
- **Path 1B (Strict `x86_64` Release Parity, `$0` for 3 to 6 Months): AWS Free Plan (`$200` / 6 mo) or GCP Trial (`$300` / 90 days)**
  1. Provision an `x86_64` `2 vCPU / 4 to 8 GB RAM` Ubuntu 24.04 VM (`t3.medium` / `e2-standard-2`) with Docker.
  2. Download the `x86_64` GitHub Release tarball (`tera-validator` + `lock.json`) and wheel (`tera_sidecar`) from `#22`, and pull `ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>:<version>`.
  3. Copy `PGFIN_STORE_DIR` (`ema.json` and `champions/*.json`) via `rsync`, set `PGFIN_LOCK_FILE=lock.json`, and start `systemd`. Note that switching architecture resets only local sandbox image digests; `ema.json` continuity is preserved.

### Stage 2: Post-launch & Mainnet scaling (64 to 256 UIDs, Multi-Wedge SQL -> Python -> Rust)

When moving from testnet demo (`3` to `8` miners) to mainnet scale (`64` to `256` UIDs) and expanding to Phase 1.5 (`/v1/jobs`), Phase 2 (Python 3.12 `sys.monitoring` + `tracemalloc`, `mechid = 1`), and Phase 3 (Rust/`PyO3`, `mechid = 2`):

- **Vertical Validator Scale:** Move the same `systemd` / Docker Compose unit onto an `8 vCPU / 16 to 32 GB` `x86_64` host and raise `MAX_CONCURRENT_SANDBOXES` (`2 -> 8`) so evaluation capacity scales linearly from `16` to `64+` candidates per round.
- **Zero-Idle Evaluation Optimizations (Phase 1.5 / `SCORING_VERSION` v6):** Pre-warm sandbox containers during the idle 600-second `COLLECT_BLOCKS` window, run a fast-fail 1-set equivalence sieve (`public[0]` + `hidden[0]`) before full 9-run `EXPLAIN` measurement, and add immunity-aware stratified sampling from metagraph `block_at_registration`.
- **Multi-Wedge Isolation:** Add dedicated sandbox runner images per workload cartridge (`postgres16`, `python312-2pass`, `rust-pyo3`) feeding the exact same `tera-scoring` kernel and `PGFIN_STORE_DIR` persistence layout.

## 4. Cutover checklist (Laptop -> Cloud VM)

```bash
# 1. Stop local validator cleanly after current round finishes writing store files
# 2. Copy state directory (never commit wallets or .env to git)
rsync -avz "$HOME/tera-state/" "<user>@<cloud-ip>:/var/lib/tera-validator/"
# 3. Verify NTP sync (required for btauth/1 10 s past / 2 s future nonce window)
ssh "<user>@<cloud-ip>" "timedatectl status && docker --version && uname -m && free -m"
# 4. Start validator + sidecar systemd services and confirm first round record
ssh "<user>@<cloud-ip>" "systemctl status tera-sidecar tera-validator --no-pager"
```
