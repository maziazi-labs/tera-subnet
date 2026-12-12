"""Generate tests/golden/plans/toy_shapes.json: EXPLAIN (FORMAT JSON) plans from PostgreSQL 16 for plan-shape hash tests.

Needs Docker and the image mirror.gcr.io/library/postgres:16 (or `postgres:16`).  Usage: python make_plans.py [OUT_FILE]
The reduction below is the reference for the plan-shape hash of Dokumentasi.md section 8.6; the Rust code must agree with the
`expect` lists. Plans come from EXPLAIN without ANALYZE, parallel workers and JIT off.
"""
import hashlib, json, subprocess, sys, time, uuid

OUT = sys.argv[1] if len(sys.argv) > 1 else "tests/golden/plans/toy_shapes.json"
IMAGE = "mirror.gcr.io/library/postgres:16"
NAME = "plans-" + uuid.uuid4().hex[:8]

def sh(*a, inp=None):
    r = subprocess.run(a, input=inp, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"{' '.join(a)}\n{r.stderr}")
    return r.stdout

def psql(sql):
    return sh("docker", "exec", "-i", NAME, "psql", "-U", "postgres", "--no-psqlrc", "-v", "ON_ERROR_STOP=1", "-At", "-f", "-", inp=sql)

sh("docker", "run", "-d", "--rm", "--name", NAME, "--network=none", "-e", "POSTGRES_PASSWORD=x", IMAGE)
try:
    for _ in range(60):
        if subprocess.run(["docker", "exec", NAME, "pg_isready", "-U", "postgres"], capture_output=True).returncode == 0:
            time.sleep(1.5); break
        time.sleep(1)
    version = psql("show server_version;").strip()
    SETUP = [
        "create table t(id int primary key, a int, b int, c text)",
        "insert into t select i, i, i % 100, 'x' || i from generate_series(1, 50000) i",
        "create table u(id int primary key, k int, v int)",
        "insert into u select i, i % 50000 + 1, i % 10 from generate_series(1, 50000) i",
        "analyze t", "analyze u",
    ]
    psql(";\n".join(SETUP) + ";")
    SEL = "select id, b from t where a = {n}"
    JOIN = "select t.id from t join u on u.k = t.a where u.v = 1"
    IDX_A = {"method": "btree", "table": "t", "columns": ["a"], "include": [], "where": None}
    IDX_AB = {"method": "btree", "table": "t", "columns": ["a"], "include": ["b"], "where": None}
    cases = [
        ("point_lookup_const_5", SEL.format(n=5), IDX_A), ("point_lookup_const_777", SEL.format(n=777), IDX_A),
        ("point_lookup_covering_index", SEL.format(n=5), IDX_AB), ("point_lookup_no_index", SEL.format(n=5), None),
        ("join_with_filter", JOIN, IDX_A),
    ]
    out = []
    for name, sql, idx in cases:
        pre = ("create index px_1 on t using btree (a" + (") include (b)" if idx and idx["include"] else ")") + ";\nanalyze t;\n") if idx else ""
        post = "drop index if exists px_1;\n" if idx else ""
        raw = psql(pre + "set max_parallel_workers_per_gather = 0;\nset jit = off;\nexplain (format json) " + sql + ";\n" + post)
        plan = json.loads(raw[raw.index("["): raw.rindex("]") + 1])
        out.append({"name": name, "sql": sql, "indexes": {"px_1": idx} if idx else {}, "plan": plan})
finally:
    subprocess.run(["docker", "rm", "-f", NAME], capture_output=True)

def reduce(node, idx):
    nt = node["Node Type"]
    ix = node.get("Index Name")
    return [nt, node.get("Join Type"), node.get("Scan Direction"), node.get("Relation Name"),
            json.dumps(idx.get(ix), sort_keys=True) if ix else None, [reduce(c, idx) for c in node.get("Plans", [])]]

def shape(case):
    red = reduce(case["plan"][0]["Plan"], case["indexes"])
    return hashlib.sha256(json.dumps(red, separators=(",", ":")).encode()).hexdigest()

h = {c["name"]: shape(c) for c in out}
expect = {
    "same_shape": [["point_lookup_const_5", "point_lookup_const_777"]],
    "different_shape": [["point_lookup_const_5", "point_lookup_covering_index", "point_lookup_no_index", "join_with_filter"]],
}
for g in expect["same_shape"]:
    assert len({h[n] for n in g}) == 1, (g, h)
for g in expect["different_shape"]:
    assert len({h[n] for n in g}) == len(g), (g, h)
doc = {
    "_meta": {
        "frozen_from": f"tooling/prototypes/fixtures/make_plans.py on PostgreSQL {version} (image {IMAGE}), 2026-12-12",
        "schema": "cases[]: name, sql, indexes (px_<n> -> structure, as the validator maps index names back to IndexSpec), plan (EXPLAIN FORMAT JSON, no ANALYZE). expect.same_shape: each list must give one plan_shape_hash. expect.different_shape: each list must give pairwise different hashes.",
        "reduction": "Node Type, Join Type, Scan Direction, Relation Name, index structure (looked up through `indexes`), child order. Costs, rows, literals, aliases, and index names are dropped (Dokumentasi.md section 8.6).",
        "setup": SETUP, "settings": ["max_parallel_workers_per_gather = 0", "jit = off"],
    },
    "schema_version": 1, "cases": out, "expect": expect,
}
import os
os.makedirs(os.path.dirname(OUT), exist_ok=True)
json.dump(doc, open(OUT, "w"), indent=1)
print("wrote", OUT, version, {k: v[:8] for k, v in h.items()})
