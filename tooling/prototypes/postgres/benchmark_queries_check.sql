\set ON_ERROR_STOP on
SET timezone='UTC';
-- TPC-H subset (columns used by Q9/Q18)
CREATE TABLE nation (n_nationkey int PRIMARY KEY, n_name char(25) NOT NULL);
CREATE TABLE part (p_partkey int PRIMARY KEY, p_name varchar(55) NOT NULL);
CREATE TABLE supplier (s_suppkey int PRIMARY KEY, s_nationkey int NOT NULL);
CREATE TABLE customer (c_custkey int PRIMARY KEY, c_name varchar(25) NOT NULL);
CREATE TABLE orders (o_orderkey bigint PRIMARY KEY, o_custkey int NOT NULL, o_totalprice numeric(15,2) NOT NULL, o_orderdate date NOT NULL);
CREATE TABLE partsupp (ps_partkey int, ps_suppkey int, ps_supplycost numeric(15,2) NOT NULL, PRIMARY KEY (ps_partkey, ps_suppkey));
CREATE TABLE lineitem (l_orderkey bigint, l_linenumber int, l_partkey int NOT NULL, l_suppkey int NOT NULL, l_quantity numeric(15,2) NOT NULL, l_extendedprice numeric(15,2) NOT NULL, l_discount numeric(15,2) NOT NULL, PRIMARY KEY (l_orderkey, l_linenumber));

PREPARE q9(text) AS
SELECT nation, o_year, SUM(amount) AS sum_profit
FROM (SELECT n_name AS nation, EXTRACT(YEAR FROM o_orderdate) AS o_year,
             l_extendedprice * (1 - l_discount) - ps_supplycost * l_quantity AS amount
      FROM part, supplier, lineitem, partsupp, orders, nation
      WHERE s_suppkey = l_suppkey AND ps_suppkey = l_suppkey AND ps_partkey = l_partkey
        AND p_partkey = l_partkey AND o_orderkey = l_orderkey AND s_nationkey = n_nationkey
        AND p_name LIKE $1) AS profit
GROUP BY nation, o_year ORDER BY nation, o_year DESC;
EXPLAIN (COSTS OFF) EXECUTE q9('%green%');

PREPARE q18(numeric) AS
SELECT c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice, SUM(l_quantity) AS sum_qty
FROM customer, orders, lineitem
WHERE o_orderkey IN (SELECT l_orderkey FROM lineitem GROUP BY l_orderkey HAVING SUM(l_quantity) > $1)
  AND c_custkey = o_custkey AND o_orderkey = l_orderkey
GROUP BY c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice
ORDER BY o_totalprice DESC, o_orderdate, o_orderkey LIMIT 100;
EXPLAIN (COSTS OFF) EXECUTE q18(300);

-- JOB-like synthetic schema (stand-in for IMDb)
CREATE TABLE title (id int PRIMARY KEY, title text NOT NULL, production_year int);
CREATE TABLE name (id int PRIMARY KEY, name text NOT NULL);
CREATE TABLE keyword (id int PRIMARY KEY, keyword text NOT NULL);
CREATE TABLE company_name (id int PRIMARY KEY, name text NOT NULL, country_code text);
CREATE TABLE cast_info (id int PRIMARY KEY, person_id int NOT NULL, movie_id int NOT NULL, role_id int NOT NULL);
CREATE TABLE movie_keyword (id int PRIMARY KEY, movie_id int NOT NULL, keyword_id int NOT NULL);
CREATE TABLE movie_companies (id int PRIMARY KEY, movie_id int NOT NULL, company_id int NOT NULL, company_type_id int NOT NULL);
PREPARE j17(text, text, text) AS
SELECT MIN(n.name) AS member_name, MIN(t.title) AS movie_title
FROM cast_info AS ci, company_name AS cn, keyword AS k, movie_companies AS mc,
     movie_keyword AS mk, name AS n, title AS t
WHERE cn.country_code = $1 AND k.keyword = $2 AND n.name LIKE $3
  AND n.id = ci.person_id AND ci.movie_id = t.id AND t.id = mk.movie_id AND mk.keyword_id = k.id
  AND t.id = mc.movie_id AND mc.company_id = cn.id AND ci.movie_id = mc.movie_id
  AND ci.movie_id = mk.movie_id AND mc.movie_id = mk.movie_id;
EXPLAIN (COSTS OFF) EXECUTE j17('[us]', 'character-name-in-title', 'B%');

-- Supabase-style audit log
CREATE TABLE audit_log_entries (id uuid PRIMARY KEY, instance_id uuid, payload jsonb NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(), ip_address varchar(64) NOT NULL DEFAULT '');
PREPARE aud(date, date) AS
SELECT (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'login') AS logins,
       (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'logout') AS logouts,
       (SELECT count(DISTINCT payload->>'actor_id') FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2) AS actors;
EXPLAIN (COSTS OFF) EXECUTE aud('2026-01-01', '2026-02-01');
-- rewrite check: SARGable range is equivalent under timezone=UTC
PREPARE aud2(date, date) AS
SELECT count(*) FILTER (WHERE payload->>'action' = 'login') AS logins,
       count(*) FILTER (WHERE payload->>'action' = 'logout') AS logouts,
       count(DISTINCT payload->>'actor_id') AS actors
FROM audit_log_entries WHERE created_at >= $1 AND created_at < $2;
EXPLAIN (COSTS OFF) EXECUTE aud2('2026-01-01', '2026-02-01');

-- Django-style multi-tenant transactions
CREATE TABLE app_txn (id bigserial PRIMARY KEY, tenant_id int NOT NULL, customer_id int NOT NULL,
  created_at timestamptz NOT NULL, amount numeric(12,2) NOT NULL);
CREATE INDEX app_txn_tenant_id_idx ON app_txn (tenant_id);
CREATE INDEX app_txn_customer_id_idx ON app_txn (customer_id);
PREPARE dj(int, bigint) AS
SELECT t.id, t.created_at, t.amount,
       (SELECT count(*) FROM app_txn t2 WHERE t2.tenant_id = t.tenant_id AND t2.customer_id = t.customer_id AND t2.created_at <= t.created_at) AS customer_seq
FROM app_txn t WHERE t.tenant_id = $1
ORDER BY t.created_at DESC, t.id DESC OFFSET $2 LIMIT 50;
EXPLAIN (COSTS OFF) EXECUTE dj(7, 5000);
SELECT 'ALL_FIVE_QUERIES_PLAN_OK' AS result;
