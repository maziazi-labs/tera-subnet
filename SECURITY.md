# Security policy

## Reporting a vulnerability

Do not open a public issue for a vulnerability. Use the repository's private vulnerability reporting
(Security tab, "Report a vulnerability"). If that is not available, write to the owner through the GitHub
profile `@maziazi` and ask for a private channel before sending details.

You get an acknowledgement within 7 days. Fixes are released as a patch version (see
[CONTRIBUTING.md](CONTRIBUTING.md), "Versions and releases").

## Scope

In scope: the Rust validator and miner, the SQL guard and sandbox (escape from the container, bypass of the
read-only role, a query that survives the guard and changes state), the sidecar (authentication bypass,
replay), the scoring code (inputs that make weights diverge between validators), and the release pipeline
(a way to publish an artifact without a release PR).

Out of scope: findings that need the owner's wallet keys, denial of service by a permitted validator against
its own miner, the public testnet (`test`) state, and third-party services.

## What never goes into an issue, a pull request, or a log

Wallet files, mnemonics, API keys, tokens, and private keys. Secrets are installed with
`pbpaste | tr -d '[:space:]' | gh secret set NAME --repo maziazi-labs/tera-subnet` and their expiry dates are
written in `docs/FINDINGS.md`.

## Known limits

The specification lists its open security risks in `Dokumentasi.md` section 15.1 (R-01 to R-31), including the
validator host that holds the hotkey and runs untrusted SQL (R-31). Read it before testing.
