-- The data of the TPC-H family (Dokumentasi.md Appendix A.1).
--
-- `dbgen` is not in the image, so this file is a deterministic SQL stand-in with the schema and
-- the row counts of `dbgen -s 0.1`: see `deploy/datasets/README.md`.

\set ON_ERROR_STOP on

-- The seed of the session: 0.42 for `main`, 0.77 for `alt`.
SELECT setseed(:'seed');

-- 5 regions.
INSERT INTO region
SELECT g, 'region ' || g, '' FROM generate_series(1, 5) AS g;

-- 25 nations, spread over the regions.
INSERT INTO nation
SELECT g, 'nation ' || g, 1 + ((g - 1) % 5), '' FROM generate_series(1, 25) AS g;

-- 1000 suppliers, each in one nation.
INSERT INTO supplier
SELECT g,
       'supplier ' || g,
       'address ' || g,
       1 + ((g - 1) % 25),
       'phone ' || g,
       round((random() * 9999)::numeric, 2),
       'comment ' || g
FROM generate_series(1, 1000) AS g;

-- 20000 parts. The name of a part carries one of the 92 colour words of the parameter domain
-- of `tpch_q09_profit_measure`, so that the query of that task matches a part.
INSERT INTO part
SELECT g,
       (ARRAY['almond', 'antique', 'aquamarine', 'azure', 'beige', 'bisque', 'black', 'blanched',
              'blue', 'blush', 'brown', 'burlywood', 'burnished', 'chartreuse', 'chiffon',
              'chocolate', 'coral', 'cornflower', 'cornsilk', 'cream', 'cyan', 'dark', 'deep',
              'dim', 'dodger', 'drab', 'firebrick', 'floral', 'forest', 'frosted', 'gainsboro',
              'ghost', 'goldenrod', 'green', 'grey', 'honeydew', 'hot', 'indian', 'ivory', 'khaki',
              'lace', 'lavender', 'lawn', 'lemon', 'light', 'lime', 'linen', 'magenta', 'maroon',
              'medium', 'metallic', 'midnight', 'mint', 'misty', 'moccasin', 'navajo', 'navy',
              'olive', 'orange', 'orchid', 'pale', 'papaya', 'peach', 'peru', 'pink', 'plum',
              'powder', 'puff', 'purple', 'red', 'rose', 'rosy', 'royal', 'saddle', 'salmon',
              'sandy', 'seashell', 'sienna', 'sky', 'slate', 'smoke', 'snow', 'spring', 'steel',
              'tan', 'thistle', 'tomato', 'turquoise', 'violet', 'wheat', 'white', 'yellow'])
         [1 + ((g - 1) % 92)] || ' ' || g,
       'manufacturer ' || (1 + ((g - 1) % 5)),
       'Brand#' || (1 + ((g - 1) % 25)),
       'STANDARD ANODIZED',
       1 + ((g - 1) % 50),
       'BOX',
       round((900 + random() * 100000)::numeric, 2),
       'comment ' || g
FROM generate_series(1, 20000) AS g;

-- 80000 rows of `partsupp`: the four suppliers of a part are four consecutive suppliers, so that
-- their nations are four consecutive nations.
INSERT INTO partsupp
SELECT p,
       1 + (((p - 1) * 4 + k) % 1000),
       1 + (random() * 9999)::int,
       round((1 + random() * 999)::numeric, 2),
       'comment ' || p
FROM generate_series(1, 20000) AS p
CROSS JOIN LATERAL generate_series(0, 3) AS k;

-- 150000 customers, spread over the nations.
INSERT INTO customer
SELECT g,
       'customer ' || g,
       'address ' || g,
       1 + ((g - 1) % 25),
       'phone ' || g,
       round((random() * 9999)::numeric, 2),
       (ARRAY['BUILDING', 'AUTOMOBILE', 'MACHINERY', 'HOUSEHOLD', 'FURNITURE'])
         [1 + ((g - 1) % 5)],
       'comment ' || g
FROM generate_series(1, 150000) AS g;

-- 150000 orders, spread over the seven years of the TPC-H calendar.
INSERT INTO orders
SELECT g,
       1 + ((g * 31) % 150000),
       (ARRAY['O', 'F', 'P'])[1 + ((g - 1) % 3)],
       round((1000 + random() * 400000)::numeric, 2),
       date '1992-01-01' + ((random() * 2555)::int),
       (ARRAY['1-URGENT', '2-HIGH', '3-MEDIUM', '4-NOT SPECIFIED', '5-LOW'])
         [1 + ((g - 1) % 5)],
       'clerk ' || (1 + ((g - 1) % 1000)),
       0,
       'comment ' || g
FROM generate_series(1, 150000) AS g;

-- 600000 rows of `lineitem`: four rows per order, each of them a different part and one of the
-- four suppliers of that part.
WITH src AS (
  SELECT 1 + ((g - 1) / 4) AS ordkey,
         (1 + ((g::bigint * 7919) % 20000))::int AS partkey,
         ((g - 1) % 4) AS k
  FROM generate_series(1, 600000) AS g
)
INSERT INTO lineitem
SELECT s.ordkey,
       s.partkey,
       1 + (((s.partkey - 1) * 4 + s.k) % 1000),
       s.k + 1,
       round((1 + random() * 50)::numeric, 2),
       round((900 + random() * 100000)::numeric, 2),
       round((random() * 0.10)::numeric, 2),
       round((random() * 0.08)::numeric, 2),
       (ARRAY['N', 'R'])[1 + (s.k % 2)],
       (ARRAY['O', 'F'])[1 + (s.k % 2)],
       o.o_orderdate + 30,
       o.o_orderdate + 10,
       o.o_orderdate + 20,
       (ARRAY['NONE', 'DELIVER IN PERSON', 'COLLECT COD', 'NONE', 'TAKE BACK RETURN'])[1 + (s.k % 5)],
       (ARRAY['REG AIR', 'AIR', 'RAIL', 'SHIP', 'TRUCK', 'MAIL', 'FOB'])[1 + (s.k % 7)],
       'comment ' || s.ordkey || '-' || (s.k + 1)
FROM src AS s
JOIN orders AS o ON o.o_orderkey = s.ordkey;

-- The perturbation of `alt` (Dokumentasi.md Appendix A.1): the keys are the keys of `main`, the
-- measures are drawn again. The variable `alt_db` is set by the build for the database `alt`.
\if :{?alt_db}
UPDATE lineitem
SET l_quantity = 1 + floor(random() * 50),
    l_discount = round((random() * 0.10)::numeric, 2),
    l_extendedprice = round((900 + random() * 100000)::numeric, 2);
UPDATE partsupp SET ps_supplycost = round((1 + random() * 999)::numeric, 2);
UPDATE orders SET o_totalprice = round((1000 + random() * 400000)::numeric, 2);
\endif
