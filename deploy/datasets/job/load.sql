-- The data of the JOB family (Dokumentasi.md Appendix A.3).
--
-- The skew of the generator concentrates the mass on the low ids, so that the join order of the
-- task matters.

\set ON_ERROR_STOP on

-- The seed of the session: 0.42 for `main`, 0.77 for `alt`.
SELECT setseed(:'seed');

INSERT INTO title
SELECT g, 'title ' || g, 1950 + (random() * 70)::int FROM generate_series(1, 200000) AS g;

INSERT INTO name
SELECT g, chr(65 + (random() * 25)::int) || 'name' || g FROM generate_series(1, 300000) AS g;

INSERT INTO keyword
SELECT g, CASE WHEN g = 1 THEN 'character-name-in-title' ELSE 'kw' || g END
FROM generate_series(1, 20000) AS g;

INSERT INTO company_name
SELECT g, 'company ' || g, (ARRAY['[us]', '[gb]', '[fr]', '[de]', '[jp]'])[1 + (random() * 4)::int]
FROM generate_series(1, 20000) AS g;

INSERT INTO cast_info
SELECT g,
       1 + floor(300000 * random() ^ 2)::int,
       1 + floor(200000 * random())::int,
       1 + (random() * 10)::int
FROM generate_series(1, 1500000) AS g;

INSERT INTO movie_keyword
SELECT g,
       1 + floor(200000 * random())::int,
       1 + floor(20000 * random() ^ 3)::int
FROM generate_series(1, 600000) AS g;

INSERT INTO movie_companies
SELECT g,
       1 + floor(200000 * random())::int,
       1 + floor(20000 * random() ^ 2)::int,
       1 + (random() * 3)::int
FROM generate_series(1, 400000) AS g;
