-- The probe of the Django family: a scan of `app_txn` with a filter on the tenant.
-- The plan of the probe is the plan whose buffers the determinism check compares.
EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)
SELECT count(*) FROM app_txn WHERE tenant_id = 1;
