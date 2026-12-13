---
title: Overview
description: "The Rust main process, the Python sidecar over a Unix socket, and the PostgreSQL 16 sandbox."
---

The subnet has three parts: the validator, the miner, and the sidecar that both of them talk to.

## The validator

The validator runs the round. It draws the parameters of the task, measures the anchor, sends the
request to the miners, evaluates the answers, and sets the weights. The anchor is measured by the
validator itself, never supplied by a miner.

## The miner

The miner answers with a plan. It may answer with a cached plan, with the plan of a language
model, or with the plan of a search over several candidates.

## The sidecar

The sidecar is a Python process that owns the wallet and the chain access. It speaks JSON Lines
over a Unix socket and exposes five commands. The Rust code never touches the chain directly.

## The sandbox

Every candidate is measured in an isolated container that runs PostgreSQL 16 with generated rows,
the statistics of the real table, a read-only role, and no network.
