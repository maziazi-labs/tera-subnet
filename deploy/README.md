# deploy

Everything an operator needs to build and run the sandbox and the testnet nodes:

- `sandbox/Dockerfile.template`: the per-family image recipe of `Dokumentasi.md` section 8.1;
- `postgresql.conf`: the settings of section 8.2;
- `datasets/`: the builders for the five task datasets (section 10.1);
- `testnet.md`: the runbook for the Bittensor testnet (`test`), including the hyperparameters of V-8.

CM-15 adds the sandbox recipe and the dataset builders; CM-22 adds the runbook.
