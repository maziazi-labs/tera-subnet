# The datasets of the sandbox images

Every family of the sandbox has a directory here, with two files:

- `schema.sql` — the schema of the family, with the baseline indexes only (the primary keys, and
  the foreign-key indexes that an ORM creates for the `django` family);
- `load.sql` — the data of the family.

The build of the image runs `schema.sql` and `load.sql` in the database `main` with the seed
`0.42` and in the database `alt` with the seed `0.77`
(`deploy/sandbox/Dockerfile.template`).

## The TPC-H family is a stand-in for `dbgen`

The specification (Dokumentasi.md Appendix A.1) asks for the data of `dbgen -s 0.1`. The TPC
tools are not in the `postgres:16` base image, and adding them would put a compiler and the
tools into the sandbox image, which the sandbox does not need. The `tpch` family is therefore a
**deterministic SQL stand-in** with the same schema and the same row counts:

| table | rows of `dbgen -s 0.1` | rows of the stand-in |
| --- | --- | --- |
| `lineitem` | ≈ 600 000 | 600 000 |
| `orders` | ≈ 150 000 | 150 000 |
| `partsupp` | ≈ 80 000 | 80 000 |
| `part` | 20 000 | 20 000 |
| `customer` | ≈ 150 000 | 150 000 |
| `supplier` | ≈ 1 000 | 1 000 |
| `nation` | 25 | 25 |
| `region` | 5 | 5 |

The differences to the data of `dbgen` are the following, and they are the residual risk of this
family:

- the names of the parts carry one of the 92 colour words of the parameter domain of
  `tpch_q09_profit_measure`, because the query of that task filters on `p_name LIKE '%word%'`
  and the words of the domain have to match a part;
- the measures are drawn with `random()` from the session seed, so they are uniform where the
  measures of `dbgen` follow the distribution of the specification;
- the keys of the tables are the sequence numbers, not the keys of `dbgen`.

The `alt` database holds the same keys with the measures drawn again, exactly as the
specification asks for (Appendix A.1).

## Known gap: the threshold of `tpch_q18_large_volume`

The parameter `$1` of `tpch_q18_large_volume` is the sum of the quantities of an order, and the
specification puts its domain at 250 – 300. With four rows of `lineitem` per order and the
quantity of a row between 1 and 50, as at `dbgen -s 0.1`, the sum of an order is at most 200, so
the domain of the specification yields no row at all. The specification marks this as `[U]` and
gives the resolution to `lock-task`: the domain of the quantity or the minimum of the result
rows is lowered there. The generator of this repository keeps the distribution of `dbgen`, so
the task needs that decision before it is locked.
