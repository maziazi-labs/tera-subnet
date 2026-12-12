"""The signed requests of the protocol against the golden vectors (Dokumentasi.md section 2.4).

The golden file is frozen evidence: it was produced with bittensor==11.3.11 and holds the
payload the SDK signs, byte for byte, and one request per outcome of the verification.
"""

from __future__ import annotations

import json
from pathlib import Path

import bittensor as bt
import pytest

from tera_sidecar import auth

GOLDEN = Path(__file__).resolve().parents[2] / "tests" / "golden" / "btauth_vectors.json"
"""The frozen golden vectors of the repository."""

GOLDEN_DATA = json.loads(GOLDEN.read_text(encoding="utf-8"))
"""The frozen golden vectors, parsed."""

VECTORS = GOLDEN_DATA["vectors"]
"""One vector per outcome of the verification."""


def test_the_golden_payload_is_the_one_the_sdk_builds() -> None:
    payload = GOLDEN_DATA["golden_payload"]
    built = bt.http_auth.build_payload(
        scheme=payload["scheme"],
        method=payload["method"],
        path=payload["path"],
        body=payload["body"].encode("utf-8"),
        nonce_ns=payload["nonce_ns"],
        sender_ss58=payload["sender"],
        receiver_ss58=payload["receiver"],
    )
    assert built.decode("utf-8").split("\n") == payload["payload_lines"]


def test_the_golden_body_hash_is_the_hash_of_the_body() -> None:
    payload = GOLDEN_DATA["golden_payload"]
    import hashlib

    digest = hashlib.sha256(payload["body"].encode("utf-8")).hexdigest()
    assert digest == payload["body_sha256"]
    assert digest in payload["payload_lines"]


def _header(headers: dict[str, str], name: str) -> str:
    """One header of a request; the names are case insensitive."""
    for key, value in headers.items():
        if key.lower() == name:
            return str(value)
    raise KeyError(name)


@pytest.mark.parametrize("vector", VECTORS, ids=[vector["name"] for vector in VECTORS])
def test_every_vector_verifies_as_documented(vector: dict) -> None:
    verify = vector["verify"]
    request = vector["request"]
    bt.http_auth.configure_verifier(
        verify["self_hotkey"],
        trusted_sender_schemes={verify["trusted_sender"]: bt.CRYPTO_SR25519},
    )
    store = bt.http_auth.InMemoryNonceStore()
    outcomes = []
    for _ in range(vector["repeat"]):
        try:
            caller = bt.http_auth.verify(
                request["headers"],
                request["body"].encode("utf-8"),
                method=request["method"],
                path=request["path"],
                self_hotkey_ss58=verify["self_hotkey"],
                nonce_store=store,
                now_ns=verify["now_ns"],
            )
            outcomes.append("ok")
            assert caller.hotkey_ss58 == _header(request["headers"], "x-bittensor-hotkey")
        except bt.http_auth.AuthError as error:
            outcomes.append(type(error).__name__)
    assert outcomes == vector["expect"]


def test_a_malformed_request_maps_to_the_malformed_code() -> None:
    with pytest.raises(auth.AuthError) as failure:
        auth.verify({}, b"", method="POST", target="/v1/optimize", self_hotkey_ss58="5abc")
    assert failure.value.code == "AUTH_MALFORMED"
