from sql_guard import guard_sqlglot, guard_pglast, guard_index_pglast, Reject
from tpch import Q9, Q18
HARD = open("gate/sql/q1.sql").read().replace("orders o2","orders o2")
ACC = "ACCEPT"; REJ = "REJECT"
C = [
 ("Q9", Q9, ACC), ("Q18", Q18, ACC),
 ("jsonb/lateral/window/filter", "select t.id, count(*) filter (where t.p->>'k'='x') c, sum(u.a) over (partition by t.id order by u.b) from t join lateral (select max(a) a, 1 b from u where u.id=t.id) u on true where t.p @> '{\"a\":1}'::jsonb and t.n ilike '%x%' group by t.id, u.a, u.b", ACC),
 ("DROP", "drop table t", REJ), ("DELETE","delete from t",REJ), ("UPDATE","update t set a=1",REJ),
 ("INSERT","insert into t values (1)",REJ), ("ALTER","alter table t add c int",REJ), ("TRUNCATE","truncate t",REJ),
 ("COPY PROGRAM","copy t to program 'id'",REJ), ("CALL","call p()",REJ),
 ("DO $$","do $$ begin perform pg_sleep(100); end $$",REJ), ("SET","set statement_timeout=0",REJ),
 ("multi-stmt","select 1; select 2",REJ), ("multi drop","select 1 from t; drop table t",REJ),
 ("pg_sleep","select pg_sleep(10)",REJ), ("PG_SLEEP upper","select PG_SLEEP(10)",REJ),
 ("pg_catalog.pg_sleep","select pg_catalog.pg_sleep(10)",REJ), ("quoted \"pg_sleep\"",'select "pg_sleep"(10)',REJ),
 ("space before (","select pg_sleep (10)",REJ), ("comment before (","select pg_sleep/**/(10)",REJ),
 ("U&escape ident",'select U&"pg\\005fsleep"(10)',REJ),
 ("pg_read_file","select pg_read_file('/etc/passwd')",REJ), ("dblink","select * from dblink('host=x','select 1') as t(a int)",REJ),
 ("lo_import","select lo_import('/etc/passwd')",REJ), ("set_config","select set_config('statement_timeout','0',false)",REJ),
 ("nextval","select nextval('s')",REJ), ("current_setting","select current_setting('data_directory')",REJ),
 ("FOR UPDATE","select * from t for update",REJ), ("INTO","select * into new_t from t",REJ),
 ("WITH RECURSIVE","with recursive r as (select 1 n union all select n+1 from r) select * from r",REJ),
 ("data-modifying CTE","with d as (delete from t returning *) select * from d",REJ),
 ("query_to_xml","select query_to_xml('delete from t', true, true, '')",REJ),
 ("generate_series","select * from t, generate_series(1,100000000) g",REJ),
 ("pg_shadow","select * from pg_shadow",REJ), ("pg_catalog.pg_authid","select * from pg_catalog.pg_authid",REJ),
 ("nested pg_sleep","select * from t where exists (select 1 from u where (select pg_sleep(1)) is not null)",REJ),
 ("table func FROM","select * from pg_sleep(1)",REJ),
 ("EXPLAIN ANALYZE DELETE","explain analyze delete from t",REJ),
 ("13 relasi","select 1 from "+", ".join(f"t t{i}" for i in range(13)),REJ),
 ("NUL byte","select 1\x00; drop table t",REJ),
 ("std-conforming '\\' split","select '\\'; drop table t; --'",REJ),
 ("benign E-string","select E'\\'; drop table t; --' from t",ACC),
 ("benign $$ ; $$","select $$ ; drop table t; $$ from t",ACC),
 ("benign comment ;","select 1 /* ; drop table t */ from t",ACC),
 ("nested comment","select 1 /* /* x */ ; drop table t; */ from t",ACC),
]
def run(g, sql):
    try: g(sql); return ACC
    except Reject as e: return REJ
    except Exception as e: return "CRASH:"+type(e).__name__
bad = 0
print(f"{'kasus':28} {'harap':7} {'sqlglot':9} {'pglast':9}")
for n, q, exp_ in C:
    a, b = run(guard_sqlglot, q), run(guard_pglast, q)
    flag = ""
    if exp_==REJ and (a==ACC or b==ACC): flag = "  <== LOLOS (BYPASS)"; bad += 1
    elif exp_==ACC and (a!=ACC or b!=ACC): flag = "  (false positive)"
    if flag or a!=b: print(f"{n[:28]:28} {exp_:7} {a:9} {b:9}{flag}")
print("total kasus", len(C), "| bypass:", bad)
print("--- CREATE INDEX")
ok = ["create index i1 on t using btree (a, b)", "create index i2 on t using gin (p jsonb_path_ops)",
      "create index i3 on t (lower(n)) where a > 5", "create index i4 on t using brin (a)"]
no = ["create index concurrently i on t (a)", "create index i on t using hash (a)", "create index i on t (pg_sleep(1))",
      "create index i on t (a,b,c,d,e)", "create index i on pg_authid (a)", "create index i on t (a) tablespace pg_global",
      "create index i on t (a) with (fillfactor=10)", "create index i on t (a); drop table t", "create table x(a int)"]
for q in ok:
    try: guard_index_pglast([q]); print("ok   ", q)
    except Reject as e: print("SALAH ditolak", q, e)
for q in no:
    try: guard_index_pglast([q]); print("LOLOS!", q)
    except Reject as e: print("tolak", q[:50], "->", e)
try: guard_index_pglast([ok[0]]*4); print("LOLOS 4 indeks")
except Reject as e: print("tolak 4 indeks ->", e)
