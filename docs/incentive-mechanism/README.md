# The incentive mechanism

The pages of the incentive mechanism of the subnet: how the work of a miner is measured, how the
measurement becomes a score, and how the score becomes a weight.

| Page | Content | Added by |
| --- | --- | --- |
| `scoring.md` | The gate, the two penalties, and the raw score of one candidate. | CM-09 |

The deduplication, the tiering, the moving average, the weight vector, and the champion are
described here when the commit that builds them lands. The specification of the whole mechanism is
section 7 of `Dokumentasi.md`, and the values that the tests hold are in
`tests/golden/scoring_golden.json`.

Every change of the sources of `crates/tera-scoring` raises the version of the scoring and changes
a page of this folder in the same pull request, so that the page and the code never drift apart.
