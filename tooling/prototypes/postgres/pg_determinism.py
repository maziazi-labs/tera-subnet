import hashlib, json, subprocess, sys
from collections import defaultdict

C = "tooling-pg16-det"
Q = {
 "join": "select d.grp, count(*), sum(f.amt) from fact f join dim d on d.id=f.dim_id "
         "where f.ts >= '2026-03-01' and f.ts < '2026-04-01' and f.flag in (1,2,3) group by d.grp order by 1",
 "border": "select count(*), sum(amt) from fact where dim_id <= 40 and flag = 3",
}
REGIMES = {
 "A_default":            "",
 "B_noparallel_nojit":   "set max_parallel_workers_per_gather=0; set jit=off;",
 "C_B+stats10000":       "set max_parallel_workers_per_gather=0; set jit=off; set default_statistics_target=10000;",
}
N_ITER, N_EXPL = 5, 3

def psql(script):
    r = subprocess.run(["docker","exec","-i",C,"psql","-U","postgres","-At","-q","-v","ON_ERROR_STOP=1"],
                       input=script, capture_output=True, text=True, timeout=600)
    if r.returncode: raise SystemExit(r.stderr)
    return r.stdout

def sig(p):
    key = (p["Node Type"], p.get("Relation Name"), p.get("Index Name"), p.get("Join Type"),
           p.get("Strategy"), p.get("Parent Relationship"))
    return [key] + [sig(c) for c in p.get("Plans", [])]

def one(regime, qname):
    sets = REGIMES[regime]
    parts = [sets, "analyze fact; analyze dim;",
             "\\echo @@STATS",
             "select md5(string_agg(attname||n_distinct::text||coalesce(most_common_freqs::text,'')||coalesce(histogram_bounds::text,''), ',' order by attname)) from pg_stats where tablename in ('fact','dim');"]
    for _ in range(N_EXPL):
        parts += ["\\echo @@PLAN", f"explain (analyze, buffers, format json) {Q[qname]};"]
    out = psql("\n".join(parts))
    chunks = out.split("@@PLAN")
    stats = chunks[0].split("@@STATS")[1].strip()
    rows = []
    for ch in chunks[1:]:
        p = json.loads(ch)[0]["Plan"]
        rows.append(dict(sig=hashlib.md5(json.dumps(sig(p)).encode()).hexdigest()[:8],
                         cost=p["Total Cost"], hit=p["Shared Hit Blocks"], read=p["Shared Read Blocks"],
                         tot=p["Shared Hit Blocks"]+p["Shared Read Blocks"], root=p["Node Type"]))
    return stats[:8], rows

res = {}
for reg in REGIMES:
    for q in Q:
        stats_set, sigs, costs, tots, hits = set(), set(), set(), set(), set()
        within_ok = True
        per_iter_tot = []
        for it in range(N_ITER):
            st, rows = one(reg, q)
            stats_set.add(st)
            sigs |= {r["sig"] for r in rows}; costs |= {r["cost"] for r in rows}
            tots |= {r["tot"] for r in rows}; hits |= {r["hit"] for r in rows}
            per_iter_tot.append(sorted({r["tot"] for r in rows}))
            root = rows[0]["root"]
        print(f"{reg:20} {q:6} stats_variants={len(stats_set)} plan_variants={len(sigs)} "
              f"cost_variants={len(costs)} hit+read_variants={len(tots)} {sorted(tots)[:4]} hit_variants={len(hits)} root={root}")
