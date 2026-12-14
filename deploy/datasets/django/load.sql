-- The data of the Django family (Dokumentasi.md Appendix A.5).
--
-- The skew of the generator puts about 17 % of the rows in the tenant 1.

\set ON_ERROR_STOP on

-- The seed of the session: 0.42 for `main`, 0.77 for `alt`.
SELECT setseed(:'seed');

INSERT INTO app_txn (tenant_id, customer_id, created_at, amount)
SELECT 1 + floor(200 * random() ^ 3)::int,
       1 + floor(20000 * random())::int,
       timestamptz '2025-01-01' + random() * interval '730 days',
       round((random() * 1000)::numeric, 2)
FROM generate_series(1, 1500000);
