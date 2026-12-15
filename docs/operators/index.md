---
title: The operators of the Tera FinOps subnet
description: "How a validator and a miner run on the Bittensor testnet (test), what a release gives, and which owner action every step needs."
---

The network of the subnet runs on the Bittensor testnet (`test`). This page is the short version
of the runbooks. The full runbook with the systemd units and the commands of every step lives in
`deploy/testnet.md` of the repository, and the check of the walking skeleton lives in
`scripts/check_testnet.sh`.

## What a release gives you

| Asset | What it is |
| --- | --- |
| `tera-validator-x86_64-unknown-linux-gnu.tar.gz` | The validator binary, the lock of the tasks (`lock.json`), and the licence. |
| `tera-miner-x86_64-unknown-linux-gnu.tar.gz` | The miner binary and the licence. |
| `tera-finops-x86_64-unknown-linux-gnu.tar.gz` | The command line of the FinOps tools and the licence. |
| `tera_sidecar-<version>-py3-none-any.whl` | The wheel of the sidecar. |
| `ghcr.io/maziazi-labs/tera-subnet:<version>` | The runtime image with the three binaries and the sidecar. |
| `ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>:<version>` | The image of a dataset family (`tpch`, `job`, `audit`, `django`). |

Every asset ships a `.sha256` file next to it, and the check of the checksum happens before the
asset is unpacked.

## The host of a miner

The demo miners run on free tier machines with one gigabyte of memory. The sidecar of the SDK
needs between 200 and 420 megabytes of resident memory when it synchronises the metagraph, so
three steps keep the host alive.

- A swapfile of two gigabytes. A host without swap is killed by the out of memory killer during
  a metagraph sync.
- The prebuilt wheel of the release in a virtual environment. The development runner keeps a
  second copy of the environment and costs about 50 megabytes of resident memory, so it is not
  used on the host.
- Two systemd units, one for the sidecar and one for the miner, with the memory of the sidecar
  capped below the memory of the host.

## The host of a validator

The validator needs more memory than a miner, because it measures the candidates of a round.
The recommended shape is four cores and eight gigabytes, with Docker for the sandbox. The
validator holds no wallet: the sidecar owns the wallet and speaks to the chain.

## The order of the steps

1. Unpack the assets and check the checksums.
2. Install the wheel of the sidecar into the virtual environment of the host.
3. Register the hotkey of the miner and of the validator on the testnet.
4. Start the sidecar and check that the handshake of the Unix socket answers.
5. Start the miner, and check that it answers a task of the local loop.
6. Start the validator, and check one round from the validator to the miner.
7. Commit and reveal the weights, and read the result on the chain.

## The owner actions

Some steps need a person, and the check stops at the first of them and says which one is
missing:

- A wallet for the miner and one for the validator, with a password that never goes on a command
  line. Set the environment variable that points to the file of the password.
- A subnet registered on the testnet, with the registration call done.
- The hyperparameters of the subnet, which the registration call sets.

## The live check

The script of the repository runs the check of the walking skeleton and prints the evidence that
the acceptance asks for: one signed round from a validator to a miner through two sidecars, and
one set of weights accepted on the testnet.

```bash
scripts/check_testnet.sh --skeleton
scripts/check_testnet.sh --soak
```

The soak mode runs for hours and reports the rounds that completed, the rounds that were
skipped, and the errors that the sidecar returned.

## The network panel of the portal

The page `/network` of the portal reads `benchmarks/network.json` and shows the netuid, the
hyperparameters, the container image, and the release tag. The file is a placeholder until the
live run of the network writes it, and the panel says so when the values are not measured yet.
