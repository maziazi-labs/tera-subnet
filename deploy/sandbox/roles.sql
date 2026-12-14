-- The roles of the sandbox (Dokumentasi.md section 8.2).
--
-- The roles live in the cluster, so this file runs once, in the database `postgres`. The
-- rights on the tables live in the databases, so `grants.sql` runs in every database.

-- The role that owns the tables and builds the indexes.
CREATE ROLE builder LOGIN;

-- The role that runs the statement of a miner. It reads and it never writes.
CREATE ROLE reader LOGIN;

-- The budget of the builder is thirty seconds; the index that does not build in that time
-- is an INDEX_BUILD_FAILED.
ALTER ROLE builder SET statement_timeout = '30s';

-- The reader never writes: its transactions are read-only, so a statement that writes
-- fails before it changes a row.
ALTER ROLE reader SET default_transaction_read_only = on;

-- The budget of the reader is ten times the wall time of the anchor of the task, clamped
-- between five and twenty seconds (section 8.2). The lock of the task holds the value.
ALTER ROLE reader SET statement_timeout = '20s';
