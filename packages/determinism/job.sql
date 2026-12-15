-- The probe of the JOB family: a scan of `cast_info` with a filter on the movie.
-- The plan of the probe is the plan whose buffers the determinism check compares.
EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)
SELECT count(*) FROM cast_info WHERE movie_id < 1000;
