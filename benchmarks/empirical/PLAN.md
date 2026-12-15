# The pre-registered plan of the three-arm run

This plan is written before the live run of the comparison of `Dokumentasi.md` section 13.3.
Every number of the run, every task of the run, and every rule of the decision are fixed here
before the first answer of the model is asked. The plan is not edited after a run: a change of
the plan is a new plan, and it says so in its own commit.

The harness that reads this plan is the subcommand `tera-finops empirical` of `crates/tera-cli`.

## 1. The question

Section 13.3 asks one question: is a subnet of specialised miners better than one agent that
runs the same loop, or is the loop of one agent already enough?

The answer of the run is a number, and the rule of the decision is fixed before the run.

## 2. The tasks

The two Must tasks of section 13.3 are the tasks of the run:

| task | family | source |
| --- | --- | --- |
| `tpch_q18_large_volume` | TPC-H | the synthetic data of the family, scale factor 0.1 |
| `oss_django_orm_pagination` | open source | the query of the Django ORM issue, anonymised |

No other task enters the run, and no task of the run is dropped after the run.

## 3. The sets of the parameters

Every task is measured on the same three sets of the parameters:

- the first public set of the task;
- the first hidden set of the task;
- the second hidden set of the task.

The sets come from the chain seed of the run, which is fixed here:

```
544552412d5355424e45542d32332101
```

The seed is the sixteen bytes `TERA-SUBNET-23!` followed by the byte `0x01`, in hexadecimal. The
same seed draws the same sets in every run of this plan, so two runs of the plan are
comparable.

The verification set of the validator is empty in this run: the harness compares the rows of
the anchor with the rows of the answer on the three sets above.

## 4. The model, the provider, and the runner

Decision D28 fixes the model of the run:

- one base model for the three arms;
- the free tier of Gemini is the primary provider, the model `gemini-2.5-flash`;
- the free plan of Groq is the fallback, the model `llama-3.3-70b-versatile`;
- the run costs no US dollars: `LLM_BUDGET_USD=0`, and the price of a million tokens in the
  file of the results is `0`.

The provider and the model of the run are read from the secrets of the workflow. The fallback
is used when the key of the primary provider is missing, and the file of the results names the
provider and the model that answered, so the reader always knows which one ran.

The run happens on a hosted `x86_64` runner of GitHub Actions. The architecture of the runner
is written in the file of the results, so a run on a machine of another family is never mixed
with a run on the runner of the plan.

Only synthetic data and the queries of open source tasks leave the runner.

## 5. The three arms

All three arms answer the same question with the same model and the same prompt, and they may
spend the same number of tokens: 24 000 tokens for every arm of every task. The budget is
the allowance, and the file of the results publishes the tokens that every arm really spent,
so the reader can check the equality of the budgets instead of taking it on trust. The prompt
of every call counts against the allowance of the arm, so an arm that calls the model many
times spends its allowance on the prompts as well as on the answers. The allowance is checked
before every call after the first one, because an arm always answers at least once: an arm
whose allowance cannot pay for one prompt spends more than the allowance, and the file of the
results publishes what it really spent. A miner whose share cannot pay for the prompt of the
task does not run, and the file of the results publishes the number of the answers that the
arm really produced.

### Arm 1: `one_shot_llm`

One call of the model. The answer of the call carries at most 4 096 tokens, the limit of one
request of the protocol of section 6.8, so the arm of one call spends less than its allowance
and the file of the results publishes what it spent.

### Arm 2: `agent_loop`

One agent that runs the loop of section 6.8: the model answers, the shared guard of `tera-sql`
checks the answer, and the refusal of the guard goes back into the next prompt. The loop makes
at most six calls and at most 4 096 tokens of answer per call.

### Arm 3: `miners_best_of_n`

N miners run the loop of section 6.8, and the best of their answers is the answer of the arm.
The run does N = 5 and N = 10, as section 13.3 asks.

The miners are not N copies of the same prompt. The miners cycle through the four orthogonal
specialist profiles of the miner of issue #19, so that the arm measures the diversity of the
solvers instead of the depth of one of them:

| miner | profile |
| --- | --- |
| 0 | `index_specialist` |
| 1 | `cte_rewrite` |
| 2 | `sargable_filter` |
| 3 | `general` |
| 4 | `index_specialist` |
| ... | the cycle continues |

The miners share the budget of the arm: the tokens that are left when a miner starts are split
between the miners that are left, and no miner spends more than its share. A share is divided by
the six calls of the loop, so the answer of one call of a miner carries at most a sixth of its
share, and a miner of arm 3 iterates less than the agent of arm 2 at the same allowance. The
tokens that every arm really spent are in the file of the results, and the reader sees the
difference.

The best answer of the arm is the equivalent answer that read the fewest blocks. An arm whose
answers are none of them equivalent keeps its best answer anyway, so that the report shows the
truth and never hides a failed arm.

The answer of a miner that never passed the guard is the anchor of the task, the way the
`llm_loop` strategy of the miner falls back to the baseline. That answer is not the answer of
the model, so the run counts it in `n` and never as an equivalent answer: an arm that the model
never answered reports a share of zero. The refusals of the loop are the attempts of one answer,
not answers of their own; the answer of an arm is the one its agent or its miner submits.

## 6. The prompt

The prompt of every call of every arm is the prompt of section 6.8. It names the speciality of
the miner, the rules of the task, the schema of the task, the anchor, the parameters, and the
refusal of the last answer of the loop.

The text of the prompt is the one of `crates/tera-cli/src/empirical/arms.rs`, and it is not
changed between this plan and the run.

## 7. The measurement

The measurement is the work of the evaluator of the validator and of the sandbox of the miner:

- the anchor of the task is measured in the container of PostgreSQL 16 of the image of the
  family of the task;
- every answer of every arm is measured the same way;
- an answer is equivalent when it returns the rows of the anchor on the sets of the parameters.

The tasks of the plan come from two families, so the run builds one image per family. Every
task is measured in the image of its own family, and the run records the digest of that image:
the digest of the first task of the run is the one at the top of the file of the results, and
the lock of every task holds the digest of the image of its own family.

The Buffer I/O of a plan is the sum of the shared blocks it hit, the shared blocks it read, the
blocks it read from the temporary files, and the blocks it wrote into the temporary files. The
reduction of an answer is the share of the Buffer I/O of the anchor that the answer did not
read, in percent.

## 8. The metrics

The file `benchmarks/results.json` holds, for every task and every arm:

- `n`: the number of the answers the arm produced for the task;
- `pct_equivalent`: the share of those answers that were equivalent, in percent;
- `median_reduction`: the median of the reductions of those answers, in percent;
- `p90_reduction`: the p90 of those reductions, in percent;
- `median_reduction_ci`: the 95 percent bootstrap confidence interval of that median;
- `tokens`: the tokens the arm spent;
- `cost_usd`: what the arm cost, in US dollars.

The metrics of an arm describe every answer the arm produced, not only the answer it chose.
The answer the arm chose is the answer of the task, in the record `best` of the task, so the
file shows the answer and the whole distribution of the answers of the arm. An answer that
returned the rows of the anchor is equivalent, and an answer that never ran, that timed out,
or that failed is not equivalent, even when the arm kept it as its best answer.

The summary of the file holds the same metrics over every task of the run, and the verdict of the
decision rule.

The bootstrap draws 2 000 resamples with a fixed seed, so the published interval is the same
in every run of this plan. The interval of a task is the bootstrap of the answers of the arm,
and the interval of the summary is the bootstrap of the medians of the tasks.

## 9. The rule of the decision

The rule of section 13.3 is the rule of the verdict of the file:

> arms 2 and 3 are approximately equal when their median reductions differ by less than 5
> percentage points and the 95 percent bootstrap confidence intervals overlap.

The verdict of the run compares arm 2 (`agent_loop`) with arm 3 (`miners_best_of_n`).

If the two arms are approximately equal, the advantage of the subnet is the deterministic
verification market, and not the claim that the competition is required. If they are not
approximately equal, the file says so, and the reader sees the gap in the file.

## 10. What the run does not do

- It does not drop a task, an arm, or an answer.
- It does not pick the best of several runs of the same plan and publish it as the run.
- It does not change the prompt, the budget, the sets, or the rule of the decision after the
  first answer is asked.
- It does not quote a number that is not in the file of the results.

The limits of the run are written here as well: two tasks are few, one model is one model, and
the free tiers of the providers cap the number of the calls. The run supports the claim that
the harness works and that the numbers are measured; it does not carry a claim about every
workload, every model, or every provider.

## 11. The run of the plan

```bash
tera-finops empirical \
  --tasks tpch_q18_large_volume,oss_django_orm_pagination \
  --budget-tokens 24000 \
  --miners 5 \
  --provider gemini \
  --model gemini-2.5-flash \
  --price-per-million 0 \
  --chain-seed 544552412d5355424e45542d32332101
```

The workflow `.github/workflows/empirical.yml` runs the same command with the keys of the
repository. It takes the number of the miners of arm 3 as an input, so the run of the plan is
two dispatches of the same tasks: one with five miners and one with ten. Every dispatch writes
its own file of results and keeps its own files of the resume; the two dispatches write the same
path of the workspace, so the file of a dispatch is the artefact of that dispatch.

Every task writes its own file under `benchmarks/empirical/runs`, and a run that starts again
reads the files it already wrote. A run that the runner of GitHub Actions stops never loses
the tasks it already measured.
