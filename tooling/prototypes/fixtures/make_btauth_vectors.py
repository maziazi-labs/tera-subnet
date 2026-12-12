"""Generate tests/golden/btauth_vectors.json from bittensor==11.3.11 (bt.http_auth).

Run with a venv that has bittensor 11.3.11:  python make_btauth_vectors.py [OUT_FILE]
sr25519 signatures are randomized, so a vector freezes ONE valid signature; tests verify it, they never re-sign.
The mnemonics are public test vectors (no value, never use them on a real network).
"""
import hashlib, json, sys, tempfile
import bittensor as bt

OUT = sys.argv[1] if len(sys.argv) > 1 else "tests/golden/btauth_vectors.json"
MN = {
    "validator": "bottom drive obey lake curtain smoke basket hold race lonely fit walk",
    "miner": "legal winner thank year wave sausage worth useful legal winner thank yellow",
    "other_miner": "letter advice cage absurd amount doctor acoustic avoid letter advice cage above",
    "untrusted": "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong",
}
d = tempfile.mkdtemp()
W = {}
for name, m in MN.items():
    w = bt.Wallet(name=name, hotkey="hk", path=d)
    w.regenerate_hotkey(mnemonic=m, use_password=False, overwrite=True, suppress=True)
    W[name] = w
S = {k: w.hotkey.ss58_address for k, w in W.items()}

NOW = 1_800_000_000_000_000_000          # frozen clock (ns) used by every vector
SEC = 1_000_000_000
BODY = b'{"schema_version":1,"task_id":"tpch_q18_large_volume","round_id":7}'
PATH = "/v1/optimize"

def headers(sender, receiver, nonce_ns, body=BODY, path=PATH, method="POST"):
    return bt.http_auth.sign(W[sender], method=method, path=path, body=body, receiver_ss58=receiver, nonce_ns=nonce_ns)

def run(vec):
    """Verify one vector with the real library; return the exception class name or 'ok'."""
    v = vec["verify"]
    bt.http_auth.configure_verifier(v["self_hotkey"], trusted_sender_schemes={S["validator"]: bt.CRYPTO_SR25519})
    store = bt.http_auth.InMemoryNonceStore()
    out = []
    for _ in range(vec.get("repeat", 1)):
        try:
            bt.http_auth.verify(vec["request"]["headers"], vec["request"]["body"].encode(), method=vec["request"]["method"],
                                path=vec["request"]["path"], self_hotkey_ss58=v["self_hotkey"], nonce_store=store, now_ns=v["now_ns"])
            out.append("ok")
        except bt.http_auth.AuthError as e:
            out.append(type(e).__name__)
    return out

def vec(name, *, sender="validator", receiver="miner", nonce_ns=NOW - SEC, now_ns=NOW, body=BODY, path=PATH, method="POST",
        verify_path=None, verify_body=None, verify_self="miner", mutate=None, repeat=1, expect=None, note=""):
    h = headers(sender, S[receiver], nonce_ns, body, path, method)
    if mutate:
        h = mutate(dict(h))
    return {
        "name": name, "note": note,
        "request": {"method": method, "path": verify_path or path, "body": (verify_body if verify_body is not None else body).decode(), "headers": h},
        "verify": {"self_hotkey": S[verify_self], "now_ns": now_ns, "trusted_sender": S["validator"]},
        "repeat": repeat, "expect": expect,
    }

drop = lambda key: (lambda h: {k: v for k, v in h.items() if k.lower() != key})
vectors = [
    vec("valid", expect=["ok"], note="signed 1 s before the frozen clock"),
    vec("valid_at_age_limit", nonce_ns=NOW - 10 * SEC, expect=["ok"], note="exactly max_age (10 s) is accepted"),
    vec("stale", nonce_ns=NOW - 11 * SEC, expect=["StaleRequest"], note="11 s old, limit 10 s"),
    vec("future_beyond_skew", nonce_ns=NOW + 3 * SEC, expect=["StaleRequest"], note="3 s in the future, limit 2 s"),
    vec("wrong_receiver", verify_self="other_miner", expect=["WrongReceiver"], note="signed for the miner, verified by another miner"),
    vec("replayed_nonce", repeat=2, expect=["ok", "ReplayedRequest"], note="the same request twice with one nonce store"),
    vec("tampered_body", verify_body=b'{"schema_version":1,"task_id":"tpch_q18_large_volume","round_id":8}', expect=["BadSignature"]),
    vec("wrong_path", verify_path="/v1/other", expect=["BadSignature"]),
    vec("untrusted_sender", sender="untrusted", expect=["BadSignature"], note="a valid signature from a hotkey with no trusted scheme"),
    vec("missing_signature_header", mutate=drop("x-bittensor-signature"), expect=["MalformedAuth"]),
    vec("unsupported_version", mutate=lambda h: {**{k: v for k, v in h.items() if k.lower() != "x-bittensor-version"}, "X-Bittensor-Version": "btauth/9"}, expect=["MalformedAuth"]),
    vec("header_case_insensitive", mutate=lambda h: {(k.upper() if k.lower() == "x-bittensor-hotkey" else k): v for k, v in h.items()}, expect=["ok"]),
]
for v in vectors:
    got = run(v)
    assert got == v["expect"], (v["name"], got, v["expect"])

golden = bt.http_auth.build_payload(scheme="sr25519", method="POST", path="/generate?stream=false", body=b'{"prompt": "hello"}',
    nonce_ns=1752076800000000000, sender_ss58="5GrwvaEF5zXb26Fz9rcQpDWS57CtERHpNehXCPcNoHGKutQY",
    receiver_ss58="5FHneW46xGXgs5mUiveU4sbTyGBzmstUspZC92UhjJM694ty")
doc = {
    "_meta": {
        "frozen_from": "tooling/prototypes/fixtures/make_btauth_vectors.py with bittensor==11.3.11 on 2026-12-12",
        "meaning": "Each vector is verified with the frozen clock `verify.now_ns` against the receiver `verify.self_hotkey`, using a fresh nonce store, with `trusted_sender` registered as sr25519. `expect` lists one outcome per attempt (`repeat` attempts). Outcome names are the exception classes of bt.http_auth.",
        "signatures": "sr25519 signatures are randomized; each vector holds one valid signature. Tests verify; they do not re-sign.",
        "keys": "The mnemonics are public test vectors. They are listed so tests can rebuild the hotkeys; never use them on a real network.",
    },
    "schema_version": 1, "protocol": "btauth/1", "scheme": "sr25519",
    "limits": {"max_age_s": 10, "allowed_skew_s": 2},
    "keys": {k: {"ss58": S[k], "mnemonic": MN[k]} for k in MN},
    "golden_payload": {
        "scheme": "sr25519", "method": "POST", "path": "/generate?stream=false", "body": '{"prompt": "hello"}',
        "nonce_ns": 1752076800000000000, "sender": "5GrwvaEF5zXb26Fz9rcQpDWS57CtERHpNehXCPcNoHGKutQY",
        "receiver": "5FHneW46xGXgs5mUiveU4sbTyGBzmstUspZC92UhjJM694ty",
        "payload_lines": golden.decode().split("\n"), "body_sha256": hashlib.sha256(b'{"prompt": "hello"}').hexdigest(),
    },
    "vectors": vectors,
}
json.dump(doc, open(OUT, "w"), indent=1, ensure_ascii=False)
print("wrote", OUT, len(vectors), "vectors; payload lines:", len(doc["golden_payload"]["payload_lines"]))
