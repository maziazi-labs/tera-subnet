import tempfile, time, json
import bittensor as bt
from fastapi import Depends, FastAPI, HTTPException, Request
from fastapi.testclient import TestClient

d = tempfile.mkdtemp()
def mk(name):
    w = bt.Wallet(name=name, hotkey="hk", path=d)
    w.create_new_coldkey(use_password=False, overwrite=True, suppress=True)
    w.create_new_hotkey(use_password=False, overwrite=True, suppress=True)
    return w
val, miner = mk("val"), mk("miner")
VAL = val.hotkey.ss58_address; MINER = miner.hotkey.ss58_address
print("hotkey type", type(val.hotkey).__name__)

bt.http_auth.configure_verifier(MINER, trusted_sender_schemes={VAL: bt.CRYPTO_SR25519})
app = FastAPI()
async def authed(request: Request):
    body = await request.body()
    target = request.scope["raw_path"].decode()
    if request.scope["query_string"]:
        target += "?" + request.scope["query_string"].decode()
    try:
        return bt.http_auth.verify(request.headers, body, method=request.method, path=target, self_hotkey_ss58=MINER)
    except bt.http_auth.AuthError as e:
        raise HTTPException(401, detail={"type": type(e).__name__, "msg": str(e)})
@app.post("/v1/optimize")
async def opt(request: Request, caller=Depends(authed)):
    return {"caller": caller.hotkey_ss58}

c = TestClient(app)
body = json.dumps({"x": 1}).encode()
def post(h, b=body): return c.post("/v1/optimize", content=b, headers=h)
h = bt.http_auth.sign(val, method="POST", path="/v1/optimize", body=body, receiver_ss58=MINER)
print("headers:", sorted(h))
print("ok      ", post(h).status_code)
print("replay  ", post(h).status_code, post(h).json())
h2 = bt.http_auth.sign(val, method="POST", path="/v1/optimize", body=body, receiver_ss58=MINER)
print("tampered", post(h2, b'{"x": 2}').status_code, post(h2, b'{"x": 2}').json())
h3 = bt.http_auth.sign(val, method="POST", path="/v1/optimize", body=body, receiver_ss58=VAL)
print("wrongrcv", post(h3).status_code, post(h3).json())
h4 = bt.http_auth.sign(val, method="POST", path="/v1/optimize", body=body, receiver_ss58=MINER, nonce_ns=time.time_ns()-60_000_000_000)
print("stale   ", post(h4).status_code, post(h4).json())
h5 = bt.http_auth.sign(val, method="POST", path="/v1/other", body=body, receiver_ss58=MINER)
print("wrongpth", post(h5).status_code, post(h5).json())
h6 = bt.http_auth.sign(val, method="POST", path="/v1/optimize", body=body, receiver_ss58=MINER)
h6 = {k.upper() if k.lower()=="x-bittensor-hotkey" else k: v for k, v in h6.items()}
print("hdr-case", post(h6).status_code)
