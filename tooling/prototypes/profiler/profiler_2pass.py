"""Eksperimen profiler 2-pass: tracemalloc (pass 1) + sys.monitoring (pass 2)."""
import sys
import time
import tracemalloc
from collections import Counter

assert sys.version_info >= (3, 12), "sys.monitoring butuh Python 3.12+"


def workload(n: int = 20000) -> int:
    data = [i * 2 for i in range(n)]
    total = 0
    for x in data:
        total += helper(x)
    return total


def helper(x: int) -> int:
    return x % 7


# ---------- Pass 1: tracemalloc ----------
def pass1_memory(fn):
    tracemalloc.start(5)
    tracemalloc.reset_peak()
    fn()
    cur, peak = tracemalloc.get_traced_memory()
    snap = tracemalloc.take_snapshot()
    top = snap.statistics("lineno")[:3]
    tracemalloc.stop()
    return cur, peak, [str(t) for t in top]


# ---------- Pass 2: sys.monitoring ----------
def pass2_events(fn, tool_name="finops-profiler"):
    mon = sys.monitoring
    tool = mon.PROFILER_ID  # 2; ID 0 debugger, 1 coverage, 2 profiler, 5 optimizer
    mon.use_tool_id(tool, tool_name)
    counts: Counter = Counter()
    code_filter = {workload.__code__, helper.__code__}

    def on_start(code, offset):
        if code in code_filter:
            counts["PY_START:" + code.co_name] += 1
        else:
            return mon.DISABLE

    def on_return(code, offset, retval):
        if code in code_filter:
            counts["PY_RETURN:" + code.co_name] += 1
        else:
            return mon.DISABLE

    def on_call(code, offset, callable_, arg0):
        if code in code_filter:
            counts["CALL"] += 1
        else:
            return mon.DISABLE

    def on_line(code, line):
        if code in code_filter:
            counts["LINE"] += 1
        else:
            return mon.DISABLE

    ev = mon.events
    mon.register_callback(tool, ev.PY_START, on_start)
    mon.register_callback(tool, ev.PY_RETURN, on_return)
    mon.register_callback(tool, ev.CALL, on_call)
    mon.register_callback(tool, ev.LINE, on_line)
    mon.set_events(tool, ev.PY_START | ev.PY_RETURN | ev.CALL | ev.LINE)
    try:
        fn()
    finally:
        mon.set_events(tool, 0)
        for e in (ev.PY_START, ev.PY_RETURN, ev.CALL, ev.LINE):
            mon.register_callback(tool, e, None)
        mon.free_tool_id(tool)
    return dict(counts)


def timeit(fn):
    t = time.perf_counter()
    fn()
    return time.perf_counter() - t


if __name__ == "__main__":
    print("python", sys.version.split()[0])
    base = min(timeit(workload) for _ in range(3))
    print(f"baseline: {base*1000:.1f} ms")

    cur, peak, top = pass1_memory(workload)
    t1 = pass1_memory.__name__
    tm = min(
        (lambda: (tracemalloc.start(5), timeit(workload), tracemalloc.stop())[1])()
        for _ in range(3)
    )
    print(f"tracemalloc(5 frames) time: {tm*1000:.1f} ms  overhead x{tm/base:.2f}")
    print("pass1 current/peak bytes:", cur, peak)
    print("pass1 top:", top[:1])

    runs = [pass2_events(workload) for _ in range(3)]
    print("pass2 run1:", runs[0])
    print("pass2 identik 3 run:", runs[0] == runs[1] == runs[2])
    mt = min(
        (lambda: (pass2_events.__name__, timeit(lambda: pass2_events(workload)))[1])()
        for _ in range(3)
    )
    print(f"sys.monitoring(4 events) time: {mt*1000:.1f} ms  overhead x{mt/base:.2f}")

    # Determinisme peak memori antar-run
    peaks = [pass1_memory(workload)[1] for _ in range(3)]
    print("peak tracemalloc 3 run:", peaks, "identik:", len(set(peaks)) == 1)

    # Bersamaan?
    tracemalloc.start(5)
    try:
        c = pass2_events(workload)
        print("bersamaan tracemalloc+monitoring: jalan, counts:", c == runs[0])
    except Exception as e:
        print("bersamaan: error", type(e).__name__, e)
    cur2, peak2 = tracemalloc.get_traced_memory()
    tracemalloc.stop()
    print(f"peak saat monitoring aktif (kontaminasi): {peak2} vs pass1 {peak}")

    # Tool id tidak dibebaskan -> error
    sys.monitoring.use_tool_id(2, "a")
    try:
        sys.monitoring.use_tool_id(2, "b")
    except ValueError as e:
        print("use_tool_id ganda:", e)
    sys.monitoring.free_tool_id(2)
