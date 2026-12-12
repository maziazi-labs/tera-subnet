import json, hashlib
from pg_determinism_lib import psql, sig
SET = "set max_parallel_workers_per_gather=0; set jit=off;"
def shape(k, target):
    out = psql(f"{SET} set default_statistics_target={target}; analyze fact;\n"
               f"explain (format json) select count(*), sum(amt) from fact where dim_id <= {k} and flag = 3;")
    p = json.loads(out)[0]["Plan"]; return p["Plans"][0]["Node Type"], p["Total Cost"]
lo = None
print("peta (target 100):")
for k in (160, 300, 600, 1200, 2400, 4800, 9600):
    print(" k=", k, shape(k, 100))
