-- The probe of the audit family: a scan of `audit_log_entries` with a filter on the instance.
-- The plan of the probe is the plan whose buffers the determinism check compares.
EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)
SELECT count(*) FROM audit_log_entries WHERE instance_id IS NOT NULL;
