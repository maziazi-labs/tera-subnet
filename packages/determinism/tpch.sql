-- The probe of the TPC-H family: a scan of `lineitem` with a filter on the ship date.
-- The plan of the probe is the plan whose buffers the determinism check compares.
EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)
SELECT count(*) FROM lineitem WHERE l_shipdate <= DATE '1998-09-01';
