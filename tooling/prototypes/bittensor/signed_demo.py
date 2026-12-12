import hashlib, tempfile, time, inspect
import bittensor as bt
from bittensor import sp_core

# golden payload from official docs (Alice -> Bob, nonce fixed)
alice = "5GrwvaEF5zXb26Fz9rcQpDWS57CtERHpNehXCPcNoHGKutQY"
bob = "5FHneW46xGXgs5mUiveU4sbTyGBzmstUspZC92UhjJM694ty"
body = b'{"prompt": "hello"}'
p = bt.http_auth.build_payload(scheme="sr25519", method="POST", path="/generate?stream=false",
    body=body, nonce_ns=1752076800000000000, sender_ss58=alice, receiver_ss58=bob)
print(p.decode().replace("\n", " | "))
print("sha256 ok:", hashlib.sha256(body).hexdigest()=="341c57448e531310fbbe83f44cea2a5e838bd9e8a6b82b269f01d0dbbc23c3cc")

d = tempfile.mkdtemp()
print([n for n in dir(bt.Wallet) if "create" in n or "unlock" in n])
