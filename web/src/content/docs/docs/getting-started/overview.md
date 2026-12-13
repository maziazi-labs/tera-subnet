---
title: Overview
description: "Install the tera-finops CLI and run the first analysis on your own workload."
---

The `tera-finops` command line tool anonymises a workload on your machine, measures it in a
PostgreSQL 16 sandbox, and writes the missing indexes as a pull request.

## The three steps

1. **Anonymise.** The `anonymize` command parses the workload with `pg_query` and replaces every
   literal with a placeholder.
2. **Measure.** The `check_query` command replays the anonymised workload in the sandbox and
   returns the plan and the Buffer I/O.
3. **Open the pull request.** The optimiser writes the statement that the plan is missing.

## The commands

```text
tera-finops anonymize --input workload.sql --output workload.anonymized.sql
tera-finops check-query --input workload.anonymized.sql
tera-finops lint-sql --input workload.anonymized.sql
```

The reference pages of the commands are generated from the `--help` output of the binary, so they
cannot drift from the code.
