"""The five commands of the protocol (Dokumentasi.md section 5.6).

The tests use a fake chain and a temporary wallet, so no test needs a node.
"""

from __future__ import annotations

import base64
from typing import Any

import bittensor as bt
import pytest

from tera_sidecar import auth
from tera_sidecar.chain import ChainError
from tera_sidecar.commands import Sidecar


class FakeChain:
    """A chain that answers from a fixed snapshot."""

    def __init__(self) -> None:
        """Start with an empty history."""
        self.snapshot_calls: list[tuple[int, list[int]]] = []
        self.weight_calls: list[tuple[int, list[int], list[float], int]] = []
        self.fail = False
        self.reject_weights = False

    def snapshot(self, netuid: int, block_hashes: list[int]) -> dict[str, Any]:
        if self.fail:
            raise ChainError("the chain is down")
        self.snapshot_calls.append((netuid, block_hashes))
        return {
            "block": 1_042,
            "finalized_block": 1_040,
            "block_hashes": {str(number): "0xabc" for number in block_hashes},
            "neurons": [
                {
                    "uid": 7,
                    "hotkey": "validator-of-uid-7",
                    "coldkey": "owner-of-uid-7",
                    "axon": "1.2.3.4:8091",
                    "validator_permit": True,
                    "total_stake": 12_345,
                }
            ],
            "hyperparameters": {
                "weights_version": 1,
                "min_allowed_weights": 3,
                "commit_reveal_weights_enabled": True,
                "tempo": 360,
                "weights_rate_limit": 100,
            },
            "blocks_since_last_weights": {"7": 12},
        }

    def set_weights(
        self, netuid: int, uids: list[int], weights: list[float], version_key: int
    ) -> dict[str, Any]:
        if self.fail:
            raise ChainError("the chain rejected the weights")
        if self.reject_weights:
            raise ChainError("WeightLimitExceeded: the weights are below the minimum")
        self.weight_calls.append((netuid, uids, weights, version_key))
        return {"ok": True, "block": 1_043}


@pytest.fixture(scope="module")
def wallet(tmp_path_factory: pytest.TempPathFactory) -> bt.Wallet:
    path = tmp_path_factory.mktemp("wallets")
    wallet = bt.Wallet(name="sidecar-test", hotkey="hk", path=str(path))
    wallet.create_new_hotkey(use_password=False, overwrite=True, suppress=True)
    return wallet


@pytest.fixture()
def chain() -> FakeChain:
    return FakeChain()


@pytest.fixture()
def sidecar(wallet: bt.Wallet, chain: FakeChain) -> Sidecar:
    return Sidecar(wallet, chain, "test")


def test_ping_answers_with_the_version_the_network_and_the_hotkey(
    sidecar: Sidecar, wallet: bt.Wallet
) -> None:
    result, failure = sidecar.dispatch("ping", {})
    assert failure is None
    assert result["sdk_version"] == bt.__version__
    assert result["network"] == "test"
    assert result["hotkey_ss58"] == wallet.hotkey.ss58_address


def test_an_unknown_command_is_a_bad_request(sidecar: Sidecar) -> None:
    result, failure = sidecar.dispatch("score", {})
    assert result == {}
    assert failure is not None
    assert failure.code == "BAD_REQUEST"


def test_sign_request_answers_with_the_headers(sidecar: Sidecar, wallet: bt.Wallet) -> None:
    body = base64.b64encode(b'{"task_id":"tpch_q18_large_volume"}').decode("ascii")
    result, failure = sidecar.dispatch(
        "sign_request",
        {
            "method": "POST",
            "target": "/v1/optimize",
            "body_b64": body,
            "receiver_ss58": "owner-of-uid-7",
        },
    )
    assert failure is None
    assert result["headers"]["X-Bittensor-Hotkey"] == wallet.hotkey.ss58_address
    assert result["headers"]["X-Bittensor-Receiver"] == ("owner-of-uid-7")


def test_verify_request_answers_with_the_hotkey_of_the_sender(
    sidecar: Sidecar, wallet: bt.Wallet
) -> None:
    body = b'{"task_id":"tpch_q18_large_volume"}'
    bt.http_auth.configure_verifier(
        wallet.hotkey.ss58_address,
        trusted_sender_schemes={wallet.hotkey.ss58_address: bt.CRYPTO_SR25519},
    )
    headers = auth.sign(
        wallet,
        "POST",
        "/v1/optimize",
        body,
        wallet.hotkey.ss58_address,
    )
    result, failure = sidecar.dispatch(
        "verify_request",
        {
            "method": "POST",
            "target": "/v1/optimize",
            "headers": headers,
            "body_b64": base64.b64encode(body).decode("ascii"),
        },
    )
    assert failure is None
    assert result["hotkey_ss58"] == wallet.hotkey.ss58_address


def test_verify_request_maps_the_failure_of_the_sdk(sidecar: Sidecar) -> None:
    result, failure = sidecar.dispatch(
        "verify_request",
        {
            "method": "POST",
            "target": "/v1/optimize",
            "headers": {},
            "body_b64": "",
        },
    )
    assert result == {}
    assert failure is not None
    assert failure.code == "AUTH_MALFORMED"


def test_sync_chain_answers_with_the_snapshot(sidecar: Sidecar, chain: FakeChain) -> None:
    result, failure = sidecar.dispatch(
        "sync_chain",
        {"netuid": 1, "block_hashes": [120], "trust_metagraph_senders": True},
    )
    assert failure is None
    assert result["block"] == 1_042
    assert result["neurons"][0]["uid"] == 7
    assert result["hyperparameters"]["weights_version"] == 1
    assert chain.snapshot_calls == [(1, [120])]


def test_sync_chain_reports_a_chain_failure(sidecar: Sidecar, chain: FakeChain) -> None:
    chain.fail = True
    result, failure = sidecar.dispatch(
        "sync_chain",
        {"netuid": 1, "block_hashes": [], "trust_metagraph_senders": False},
    )
    assert result == {}
    assert failure is not None
    assert failure.code == "INTERNAL"


def test_set_weights_forwards_the_arguments(sidecar: Sidecar, chain: FakeChain) -> None:
    result, failure = sidecar.dispatch(
        "set_weights",
        {"netuid": 1, "uids": [3, 7], "weights": [0.6, 0.4], "version_key": 5},
    )
    assert failure is None
    assert result == {"ok": True, "block": 1_043}
    assert chain.weight_calls == [(1, [3, 7], [0.6, 0.4], 5)]


def test_set_weights_rejects_uids_and_weights_of_a_different_length(sidecar: Sidecar) -> None:
    result, failure = sidecar.dispatch(
        "set_weights",
        {"netuid": 1, "uids": [3, 7], "weights": [0.6], "version_key": 5},
    )
    assert result == {}
    assert failure is not None
    assert failure.code == "BAD_REQUEST"


def test_set_weights_maps_a_refusal_of_the_chain_to_weights_rejected(
    sidecar: Sidecar, chain: FakeChain
) -> None:
    chain.reject_weights = True
    result, failure = sidecar.dispatch(
        "set_weights",
        {"netuid": 1, "uids": [3, 7], "weights": [0.6, 0.4], "version_key": 5},
    )
    assert result == {}
    assert failure is not None
    assert failure.code == "WEIGHTS_REJECTED"
    assert "WeightLimitExceeded" in failure.message
    assert chain.weight_calls == []
