import json, subprocess, hashlib
from pg_determinism_lib import psql, sig
SET = "set max_parallel_workers_per_gather=0; set jit=off;"
def plan(k, target):
    out = psql(f"{SET} set default_statistics_target={target}; analyze fact;\n"
               f"explain (format json) select count(*), sum(amt) from fact where dim_id <= {k} and flag = 3;")
    p = json.loads(out)[0]["Plan"]
    s = json.dumps(sig(p))
    return hashlib.md5(s.encode()).hexdigest()[:6], p["Total Cost"], s
for target in (100, 10000):
    print("== default_statistics_target", target)
    for k in (20, 30, 40, 50, 60, 70, 80, 100, 130, 160):
        res = [plan(k, target) for _ in range(6)]
        shapes = {r[0] for r in res}
        if len(shapes) > 1:
            print(f"k={k}: PLAN FLIP -> {len(shapes)} bentuk;", {r[0]: r[2][:110] for r in res})
        else:
            print(f"k={k}: stabil {res[0][2][:70]}  cost_variants={len({r[1] for r in res})}")
