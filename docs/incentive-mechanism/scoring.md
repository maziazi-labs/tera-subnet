# The raw score

This page holds the part of the scoring that CM-09 built: the gate, the two penalties, and the
raw score of one candidate. The deduplication, the tiering, and the champion follow in the later
commits of the scoring engine.

## The anchor

Every candidate is measured against the anchor of the task: the original query on the original
schema with no new indexes. The validator measures the anchor in the same image and with the same
settings as the candidates, at the start of the evaluation window, and the anchor never comes
from a miner.

| Name | Meaning |
| --- | --- |
| `R0` | Buffer I/O of the anchor. |
| `C0` | Planner cost of the anchor. |
| `L0` | Node count of the plan of the anchor query. |

## The candidate

| Name | Meaning |
| --- | --- |
| `R` | Buffer I/O of the candidate. |
| `C` | Planner cost of the candidate. |
| `L` | Node count of the plan of the candidate query. |
| `index_ratio` | Size of the new indexes over the size of the tables that received a new index. |

The buffer count and the planner cost are the medians over the three measured parameter sets. The
buffer count of a plan node holds the reads and the writes of that node and of its children, and
the planning buffers are not counted. The index ratio is `0.0` when the candidate adds no index,
so that nothing is divided by zero.

## The gate

The gate `G` is one or zero. It is one when the static guard passes, the maintainability gate
passes, the results of the candidate are equal to the results of the anchor on every parameter set
and on both instances of the data set, no statement of the miner timed out or failed, every
measured set is stable, and the index ratio is at most one. Any other case closes the gate, and
the reason of the failure is the reason of the entry. A closed gate gives the score of zero, no
matter what the candidate did.

## The penalties

Two penalties soften the score of a candidate that buys its result with the size of its indexes
or with the size of its plan.

```
X = exp(-0.5 * max(0, index_ratio - 0.25))
P = exp(-0.25 * max(0, L / L0 - 3))
```

`X` is one while the new indexes stay below a quarter of the size of the tables they index, and it
falls with the half of the excess above that. `P` is one while the plan of the candidate stays
below three times the plan of the anchor, and it falls with a quarter of the excess above that.
A candidate that adds no index has the ratio of zero and the penalty `X` of one, and a candidate
with the plan of the anchor has the ratio of one and the penalty `P` of one.

## The raw score

```
I = G * (0.75 * max(0, (R0 - R) / R0) + 0.25 * max(0, (C0 - C) / C0)) * X * P
```

The score of a candidate is the product of the gate, the improvement, and the two penalties. The
improvement is the share of the buffer count that the candidate saves, with the weight of `0.75`,
plus the share of the planner cost that it saves, with the weight of `0.25`. A candidate that
saves nothing has the score of zero, and a candidate that is slower or more expensive than the
anchor never has a negative share.

The score is between zero and one. It never grows with the buffer count, with the planner cost,
with the index ratio, or with the node count of the plan.

## The hard cap

A candidate that adds more index than the size of the tables it indexes has an index ratio above
one. The gate of that candidate is closed, the reason of the entry is `INDEX_SIZE_HARD_CAP`, and
its score is zero.

The cap does not remove the region between a quarter and one. A candidate with a ratio of exactly
one keeps the soft penalty of the index and can still beat a compact honest candidate: the case G
of the golden file scores 0.549831 and the case D scores 0.5. The residual risk R-14 of the
specification holds that gap, and the limit of three new indexes bounds it.

## The constants

| Constant | Value | Meaning |
| --- | --- | --- |
| `W_R` | 0.75 | Weight of the buffer count in the improvement. |
| `W_C` | 0.25 | Weight of the planner cost in the improvement. |
| `X_K` | 0.5 | Scale of the penalty of the index. |
| `X_THRESHOLD` | 0.25 | Index ratio below which the penalty of the index is one. |
| `INDEX_RATIO_HARD` | 1.0 | Index ratio above which the gate is closed. |
| `P_K` | 0.25 | Scale of the penalty of the plan. |
| `P_THRESHOLD` | 3.0 | Plan ratio below which the penalty of the plan is one. |
| `MIN_R0` | 5000 | Least buffer count of an anchor that may be scored. |

## The anchor of a task has to be valid

The raw score returns an error when the buffer count of the anchor is below `MIN_R0`, when the
planner cost of the anchor is zero or negative, when the node count of the anchor is zero, or
when any measured value is not a number or is negative. The floor of the buffer count is checked
once, when the task is registered, and not in every round.

## The version of the formula

`SCORING_VERSION` in `crates/tera-scoring/src/constants.rs` is the version of the formula. It was
raised to two with this commit, and the file `tests/golden/scoring_golden.json` carries the same
number, so that the tests hold the version of the code. The owner of the subnet sets the
on-chain hyperparameter `weights_version` to the same number on the Bittensor testnet (`test`),
so that the validators and the miners of the subnet read the same formula.

Every change of the sources of `crates/tera-scoring` raises the version by one and changes a page
of this folder in the same pull request. The rules V-7 and V-10 of section 12 of the
specification hold that obligation.

## The same result on every platform

The engine computes `exp` and `pow` through the `libm` crate only, so that every platform agrees
on the result of a round and every validator computes the same weight. The values of the golden
file hold within a tolerance of 1e-6, and the tests of the crate read that file instead of
writing the numbers in the test.
