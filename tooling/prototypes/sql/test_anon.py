import sqlglot
from sqlglot import exp
from sql_anon import Anonymizer, ast_hash, canonical, DIALECT
from tpch import Q9, Q18

def norm(sql):  # bentuk acuan: tanpa komentar, huruf kecil
    t = sqlglot.parse_one(sql, read=DIALECT)
    for n in t.walk(): n.comments = None
    for i in t.find_all(exp.Identifier):
        if not i.args.get("quoted") or i.name == i.name.lower(): i.set("this", i.name.lower()); i.set("quoted", False)
    return t.sql(dialect=DIALECT, comments=False)

a = Anonymizer(salt=b"epoch-2026-12-12")
for name, q in [("Q9", Q9), ("Q18", Q18)]:
    an = a.anonymize(q)
    back = a.deanonymize(an)
    print(name, "anon:", an[:150].replace("\n"," "), "...")
    print(name, "round-trip AST sama:", norm(back) == norm(q))
    leaked = [w for w in ("lineitem","orders","nation","supplier","customer","c_name","l_quantity","green") if w in an.lower()]
    print(name, "kebocoran nama asli:", leaked)

# kasus sulit
hard = """
/* rahasia: tabel billing */ WITH Recent AS (SELECT u.id, u."UserName", u.payload->>'email' AS em FROM public.users u -- komentar
  WHERE u.payload @> '{"vip": true}'::jsonb AND u.name ILIKE 'Acme%') 
SELECT r.id, r.em AS contact, count(*) FILTER (WHERE o.total > 100) AS big, row_number() OVER (PARTITION BY r.id ORDER BY o.created_at) rn
FROM Recent r JOIN public.orders o ON o.user_id = r.id GROUP BY r.id, contact ORDER BY contact, 1 DESC
"""
an = a.anonymize(hard); print("\nHARD anon:", an)
print("HARD round-trip:", norm(a.deanonymize(an)) == norm(hard))
print("literals keep vs hash: ", Anonymizer(b"x", "keep").anonymize("select 1 from t where a='Acme'"))

# canonical hash
base = "WITH x AS (SELECT a.id, a.v FROM t a WHERE a.v > 5 AND a.id = 3) SELECT x.id FROM x JOIN u b ON b.id = x.id WHERE b.k = 'z' AND x.v < 9"
same1 = "with Y as (select q.id, q.v from t q where 3 = q.id and q.v > 5) select Y.id from Y join u z on Y.id = z.id where Y.v < 9 and z.k = 'z' -- c"
same2 = "WITH   cte AS (SELECT p.id,p.v FROM t AS p WHERE p.v>5 AND p.id=3)\nSELECT cte.id FROM cte JOIN u AS w ON w.id=cte.id WHERE w.k='z' AND cte.v<9"
diff1 = base.replace("a.v > 5", "a.v > 6")
diff2 = base.replace("JOIN u b", "LEFT JOIN u b")
diff3 = base.replace("x.v < 9", "x.v <= 9")
for n, s in [("base",base),("same1",same1),("same2",same2),("diff1",diff1),("diff2",diff2),("diff3",diff3)]:
    print(n, ast_hash(s))
print("same1==base", ast_hash(same1)==ast_hash(base), "same2==base", ast_hash(same2)==ast_hash(base))
print("diff beda:", len({ast_hash(x) for x in (base,diff1,diff2,diff3)})==4)
print(canonical(same1))
