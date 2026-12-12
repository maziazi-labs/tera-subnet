\set ON_ERROR_STOP on
CREATE TABLE customer (c_custkey int PRIMARY KEY, c_name varchar(25) NOT NULL);
CREATE TABLE orders (o_orderkey bigint PRIMARY KEY, o_custkey int NOT NULL, o_totalprice numeric(15,2) NOT NULL, o_orderdate date NOT NULL);
CREATE TABLE lineitem (l_orderkey bigint, l_linenumber int, l_quantity numeric(15,2) NOT NULL, PRIMARY KEY (l_orderkey, l_linenumber));
PREPARE q18(numeric, date) AS
SELECT c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice, SUM(l_quantity) AS sum_qty
FROM customer, orders, lineitem
WHERE o_orderkey IN (SELECT l_orderkey FROM lineitem GROUP BY l_orderkey HAVING SUM(l_quantity) > $1)
  AND o_orderdate >= $2 AND c_custkey = o_custkey AND o_orderkey = l_orderkey
GROUP BY c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice
ORDER BY o_totalprice DESC, o_orderdate, o_orderkey LIMIT 100;
EXPLAIN (COSTS OFF) EXECUTE q18(250, '1992-01-01');
SELECT 'Q18V2_OK' AS result;
