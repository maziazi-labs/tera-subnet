"""Reference implementation of the deterministic parameter sampler (spec section 8.3, decision D39).

Frozen evidence, not maintained and not imported by any crate. It produced
tests/golden/prng_vectors.json; the Rust implementation in crates/tera-tasks must match it.
Run: python3 prng_reference.py [path/to/prng_vectors.json]  (writes the vectors file).
"""
import hashlib
import json
import sys
from datetime import date, timedelta

M64 = (1 << 64) - 1
TAG_PUBLIC = b"pgfin/public/v1"
TAG_HIDDEN = b"pgfin/hidden/v1"


def seed32(tag: bytes, seed: bytes, task_id: str, set_index: int) -> bytes:
    assert len(seed) == 32
    h = hashlib.blake2b(digest_size=32)
    h.update(tag + seed + task_id.encode("utf-8") + set_index.to_bytes(4, "big"))
    return h.digest()


class SplitMix64:
    def __init__(self, state: int):
        self.state = state & M64
        self.draws = 0

    @classmethod
    def from_seed32(cls, s32: bytes):
        return cls(int.from_bytes(s32[:8], "big"))

    def next(self) -> int:
        self.state = (self.state + 0x9E3779B97F4A7C15) & M64
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        self.draws += 1
        return z ^ (z >> 31)

    def below(self, n: int) -> int:
        assert 1 <= n <= 1 << 32
        limit = (1 << 64) - ((1 << 64) % n)
        while True:
            x = self.next()
            if x < limit:
                return x % n


def draw_param(rng: SplitMix64, kind: str, spec: dict):
    if kind == "int_range":
        step = spec.get("step", 1)
        lo, hi = spec["min"], spec["max"]
        assert (hi - lo) % step == 0
        return lo + step * rng.below((hi - lo) // step + 1)
    if kind == "choice":
        v = spec["values"]
        return v[rng.below(len(v))]
    if kind == "date_range":
        a, b = date.fromisoformat(spec["start"]), date.fromisoformat(spec["end"])
        days = (b - a).days
        return (a + timedelta(days=rng.below(days + 1))).isoformat()
    if kind == "date_window":
        a, b = date.fromisoformat(spec["start_min"]), date.fromisoformat(spec["start_max"])
        start = a + timedelta(days=rng.below((b - a).days + 1))
        span = spec["span_min"] + rng.below(spec["span_max"] - spec["span_min"] + 1)
        return [start.isoformat(), (start + timedelta(days=span)).isoformat()]
    if kind == "text_template":
        out = spec["template"]
        for i, vals in enumerate(spec["slots"]):
            out = out.replace("{%d}" % i, vals[rng.below(len(vals))])
        return out
    raise ValueError(kind)


def draw_set(tag: bytes, seed: bytes, task_id: str, set_index: int, params: list):
    rng = SplitMix64.from_seed32(seed32(tag, seed, task_id, set_index))
    return [draw_param(rng, p["kind"], p["spec"]) for p in params]


def build_vectors():
    seed_a = bytes(range(32))
    seed_b = hashlib.blake2b(b"pgfin prng vector seed B", digest_size=32).digest()
    seeds = {"A": seed_a.hex(), "B": seed_b.hex()}
    sm_raw = []
    for st in (0, 0x123456789ABCDEF0, M64):
        r = SplitMix64(st)
        sm_raw.append({"state": "0x%016x" % st, "outputs": ["0x%016x" % r.next() for _ in range(4)]})
    assert sm_raw[0]["outputs"][0] == "0xe220a8397b1dcdaf"
    seed_rows = []
    for tag, sk, task, idx in [(TAG_PUBLIC, "A", "tpch_q18_large_volume", 0), (TAG_HIDDEN, "A", "tpch_q18_large_volume", 0),
                               (TAG_HIDDEN, "A", "tpch_q18_large_volume", 1), (TAG_HIDDEN, "B", "oss_django_orm_pagination", 3)]:
        s = seed32(tag, bytes.fromhex(seeds[sk]), task, idx)
        seed_rows.append({"tag": tag.decode(), "seed": sk, "task_id": task, "set_index": idx,
                          "seed32": s.hex(), "initial_state": "0x%016x" % int.from_bytes(s[:8], "big")})
    below_rows = []
    n_rej = 3_000_000_000
    rej_rem = (1 << 64) % n_rej
    for n, raws in [(1, [0xFFFFFFFFFFFFFFFF]), (7, [13]), (1 << 32, [0xFFFFFFFFFFFFFFFF]),
                    ((1 << 32) - 1, [0xFFFFFFFFFFFFFFFF - 5]),
                    (n_rej, [M64, M64 - rej_rem + 1, 12345])]:
        it = iter(raws)
        limit = (1 << 64) - ((1 << 64) % n)
        used = 0
        while True:
            x = next(it)
            used += 1
            if x < limit:
                res = x % n
                break
        below_rows.append({"n": n, "raw_sequence": ["0x%016x" % x for x in raws], "expected": res, "draws_consumed": used})
    tenants = [101, 205, 317, 422, 538, 649, 760, 871]
    tasks = {
        "tpch_q18_large_volume": [
            {"name": "qty", "kind": "int_range", "spec": {"min": 250, "max": 300}},
            {"name": "order_date", "kind": "date_range", "spec": {"start": "1992-01-01", "end": "1994-12-31"}}],
        "oss_django_orm_pagination": [
            {"name": "tenant", "kind": "choice", "spec": {"values": tenants}},
            {"name": "offset", "kind": "int_range", "spec": {"min": 0, "max": 20000, "step": 50}}],
        "vector_all_kinds": [
            {"name": "country", "kind": "choice", "spec": {"values": ["us", "de", "fr", "jp", "id"]}},
            {"name": "n", "kind": "int_range", "spec": {"min": 0, "max": (1 << 32) - 2}},
            {"name": "day", "kind": "date_range", "spec": {"start": "2026-01-01", "end": "2026-12-31"}},
            {"name": "win", "kind": "date_window", "spec": {"start_min": "2026-01-01", "start_max": "2026-11-30", "span_min": 7, "span_max": 60}},
            {"name": "pat", "kind": "text_template", "spec": {"template": "%{0}-{1}%", "slots": [["red", "green", "blue"], ["a", "b", "c", "d"]]}}],
    }
    sets = []
    for task, params in tasks.items():
        for tag, sk, idxs in [(TAG_PUBLIC, "B", (0, 1)), (TAG_HIDDEN, "A", (0, 1, 2, 3)), (TAG_HIDDEN, "B", (0, 1))]:
            for idx in idxs:
                vals = draw_set(tag, bytes.fromhex(seeds[sk]), task, idx, params)
                sets.append({"task_id": task, "tag": tag.decode(), "seed": sk, "set_index": idx,
                             "values": {p["name"]: v for p, v in zip(params, vals)}})
    return {"schema_version": 1,
            "algorithm": "seed32 = BLAKE2b-256(tag || seed32raw || task_id utf8 || set_index u32 big-endian); SplitMix64 state = first 8 bytes of seed32 (big-endian); below(n) = rejection sampling on x < 2^64 - (2^64 mod n), result x mod n; every call consumes at least one draw",
            "seeds": seeds, "splitmix64_raw": sm_raw, "seed32": seed_rows, "below": below_rows,
            "tasks": tasks, "sets": sets}


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "prng_vectors.json"
    v = build_vectors()
    with open(out, "w") as f:
        json.dump(v, f, indent=2)
        f.write("\n")
    print("wrote", out, len(v["sets"]), "sets,", len(v["below"]), "below rows")
