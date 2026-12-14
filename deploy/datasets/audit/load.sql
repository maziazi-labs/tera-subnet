-- The data of the audit family (Dokumentasi.md Appendix A.4).
--
-- The identifier of a row is `md5(g::text)::uuid`, so that it is the same in every build.

\set ON_ERROR_STOP on

-- The seed of the session: 0.42 for `main`, 0.77 for `alt`.
SELECT setseed(:'seed');

INSERT INTO audit_log_entries
SELECT md5(g::text)::uuid,
       '00000000-0000-0000-0000-000000000001',
       jsonb_build_object(
         'action', (ARRAY['login', 'login', 'login', 'logout', 'logout', 'token_refresh',
                          'token_refresh', 'user_signedup', 'user_deleted'])[1 + (random() * 8)::int],
         'actor_id', 'u' || (1 + floor(5000 * random() ^ 2)::int)),
       timestamptz '2026-01-01' + random() * interval '365 days',
       '10.0.' || (random() * 255)::int || '.' || (random() * 255)::int
FROM generate_series(1, 1500000) AS g;
