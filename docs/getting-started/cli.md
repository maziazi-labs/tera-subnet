---
title: The tera-finops command line
description: "Anonymise, lint, and lock a workload on your own machine with the tera-finops command line."
---

The `tera-finops` command line is the local part of the zero-leak FinOps pipeline. It runs on
your machine, it never sends your workload to a service, and it writes the artefacts that the
rest of the pipeline reads.

## The pipeline

The pipeline of the FinOps work has four steps, and the first one is the command line:

1. **Scrub.** The workload of the customer is anonymised on the machine of the customer. The
   names of the schemas, the tables, the columns, the aliases, and the CTEs become tokens, and
   the literals become parameters. The keys of the JSON operators are masked as well, because a
   key can carry the name of a customer.
2. **Measure.** The anonymised workload is measured in a sandbox, and the plan and the Buffer
   I/O of the query come back.
3. **Score.** The measurement is scored against the anchor of the task, and the score of the
   candidate follows the rules of the scoring kernel.
4. **Publish.** The missing index of the customer is written as a pull request against the
   database of the customer.

The first step is the one that decides whether the pipeline can run at all. A workload that
leaks the name of a customer, a comment, or a secret must never leave the machine of the
customer, so the scrub happens there, and only the anonymised artefact travels.

The scrubber of today handles the workload of PostgreSQL. The same shape generalizes to the
workloads of Python and of Rust in the later phases: the scrubber of each language replaces the
names and the literals of that language, and the rest of the pipeline does not change.

## The commands

```text
tera-finops anonymize --query <PATH> [--ddl <PATH>] --out <BUNDLE_JSON> [--mapping-out <TOKEN_MAP_JSON>]
tera-finops deanonymize --bundle <TOKEN_MAP_JSON> (--sql <PATH> | --index-spec <JSON_PATH>)
tera-finops lint-sql <PATH>...
tera-finops lock-task [--dry-run] <TASK_ID>
tera-finops empirical [--tasks <ID,ID>] [--budget-tokens <N>] [--miners <N>] [--model <ID>]
tera-finops version
```

Every command writes its own help with `--help`.

### anonymize

`anonymize` reads the query of the customer and the schema of the customer, and writes the
anonymised bundle.

```bash
tera-finops anonymize \
  --query workload.sql \
  --ddl schema.sql \
  --out workload.bundle.json \
  --mapping-out workload.tokens.json
```

The bundle holds the anonymised DDL, the anonymised query, and the signature of the parameters.
It is the artefact that travels, so it holds nothing else. The map of the tokens is the only way
back to the original names, and the values of the parameters are the values of the customer, so
neither of them travels with the bundle: `--mapping-out` writes them to a separate file, and the
file stays with the customer.

The tokenization is deterministic. The same salt and the same workload always give the same
tokens, so two runs of the pipeline can be compared. The salt is read from the system, and a
different salt gives different tokens.

### deanonymize

`deanonymize` is the way back. It restores the SQL of the customer from the anonymised query and
the map of the tokens, and it writes the index that the pipeline found.

```bash
tera-finops deanonymize --bundle workload.tokens.json --sql workload.anonymized.sql
tera-finops deanonymize --bundle workload.tokens.json --index-spec index.json
```

The index is written as `CREATE INDEX CONCURRENTLY`, so that the index of the pull request does
not lock the table of the customer while it is built.

### lint-sql

`lint-sql` runs the guard and the gate of the repository on the statements of the customer, and
it writes one line per statement. It fails when the guard or the gate refuses a statement.

```bash
tera-finops lint-sql workload.sql
```

The guard holds the rules of the SQL of the customer: the size of the statement, the shape of
the statement, the tables that are read, and the functions that are called. The gate holds the
rules of the shape of the query, such as the depth of the subqueries and the number of the CTEs.

### lock-task

`lock-task` writes the lock of a task, the record of what the anchor of the task measured. The
measurement of the anchor is read from the standard input as JSON, because the measurement job
is the one that runs the anchor.

```bash
tera-finops lock-task tpch_q09_profit_measure < measurement.json
tera-finops lock-task --dry-run tpch_q09_profit_measure < measurement.json
```

The command fails when a rule of the lock does not hold: the anchor read enough buffers, it ran
in at most two seconds, its buffers agreed over its runs, every table of the dataset holds at
most two million rows, the anchor returned enough rows over the sampled parameter sets, and a
table of all answers does not fit into a solution. The `--dry-run` flag measures the lock and
writes nothing.

### empirical

`empirical` runs the three arms of the comparison of `Dokumentasi.md` section 13.3 and writes
the file of the results that the portal reads.

```bash
tera-finops empirical \
  --tasks tpch_q18_large_volume,oss_django_orm_pagination \
  --budget-tokens 24000 \
  --miners 5 \
  --provider gemini \
  --model gemini-2.5-flash \
  --price-per-million 0
```

The three arms answer the same tasks with the same model and the same token budget:

- `one_shot_llm`: one call of the model;
- `agent_loop`: one agent that runs the loop of section 6.8;
- `miners_best_of_n`: N miners that run the same loop with the four specialist profiles of the
  miner, and the best of their answers.

The anchors and the answers are measured in the sandbox of PostgreSQL 16, and the file of the
results holds, for every task and every arm, the share of the equivalent answers, the median
and the p90 reduction of the Buffer I/O, the 95 percent bootstrap confidence interval of the
median, the tokens the arm spent, and the verdict of the decision rule of section 13.3.

The run is resumable. Every task writes its own file under `benchmarks/empirical/runs`, and a
run that starts again reads the task it already measured, when the file is a run of the same
provider, model, allowance, seed, and miner count, so a run of one configuration never resumes
the tasks of another one. A file that the run cannot read is measured again.

The `--image` flag names the image of the sandbox of the run, and the `--image-digest` flag
names the digest of that image, which the file of the results holds. The flag holds one digest
for every task, or a list of `family=digest` pairs when the tasks of the run come from more than
one family, so that every task records the digest of the image of its own family.

The plan of the run is pre-registered in `benchmarks/empirical/PLAN.md`, and the shape of the
file of the results is described in `docs/reference/results.schema.json`.

The `--fake` flag runs the whole harness without a key and without a container: the model and
the measurer are replaced by doubles, so the tests of the repository and a local check of the
command line need no account and no Docker.

```bash
tera-finops empirical --fake --out /tmp/results.json --runs-dir /tmp/runs
tera-finops empirical --dry-run
```

## The rules of the text

The text under `docs/` and under `web/` is English with US spelling, plain and direct, with no
em dash character and none of the phrases that `CONTRIBUTING.md` lists. The command
`npm run scan:text` in the `web/` directory runs the scan.
