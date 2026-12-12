import time, json
import sqlfluff
from sqlfluff.core import FluffConfig, Linter
from tpch import Q9, Q18
Q1 = open("gate/sql/q1.sql").read()
CORE = "AL04,AL05,AL08,AL09,AM01,AM02,AM05,AM08,CV05,CV08,ST03,ST08,RF01,RF03"
cfg = FluffConfig(overrides={"dialect": "postgres", "rules": CORE})
lin = Linter(config=cfg)
for name, q in [("q1", Q1), ("Q9", Q9), ("Q18", Q18), ("broken", "SELECT FROM WHERE ((")]:
    t = time.perf_counter()
    r = lin.lint_string(q)
    dt = (time.perf_counter() - t) * 1000
    print(name, f"{dt:.0f} ms", [(v.rule_code(), v.line_no) for v in r.get_violations()])
t = time.perf_counter()
print("sqlfluff.lint API:", [v["code"] for v in sqlfluff.lint(Q18, dialect="postgres", rules=["AL04","AM05"])], f"{(time.perf_counter()-t)*1000:.0f} ms")
# determinisme 3 run
outs = [json.dumps([(v.rule_code(), v.line_no) for v in lin.lint_string(Q9).get_violations()]) for _ in range(3)]
print("deterministik:", len(set(outs)) == 1)
