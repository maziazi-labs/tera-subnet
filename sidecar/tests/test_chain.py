"""The read of the SDK 11 chain (Dokumentasi.md section 5.6).

`Subtensor.read("metagraph", ...)` answers a dict in `bittensor==11.3.11`: the nodes sit in
parallel lists and an axon is a dict with the packed `ip` and `ip_type`. These tests pin that
shape, so a change of the SDK fails here and not in the live check.

The tests of the retry of a dead connection live here too: the chain opens a new
connection when the socket of an idle run dies, and it never retries a chain that
refused the call.
"""

from __future__ import annotations

from types import SimpleNamespace
from typing import Any

import pytest
from bittensor.result import RpcConnectionError

import tera_sidecar.chain as chain_module
from tera_sidecar.chain import (
    ChainError,
    SubtensorChain,
    _axon,
    _block_hash,
    _hyperparameters,
    _neurons,
)


class FakeSubtensor:
    """A chain that answers one block and one metagraph."""

    def __init__(
        self, metagraph: dict[str, Any], block: int = 100, block_hash: str = "0xaa"
    ) -> None:
        """Fix the answer of every read."""
        self.metagraph = metagraph
        self.block = block
        self.finalized_block = block - 2
        self.block_hash = block_hash

    def read(self, name: str, **arguments: object) -> object:
        """Answer the metagraph and the block, like the SDK 11."""
        if name == "metagraph":
            return self.metagraph
        if name == "block_info":
            return {"number": str(self.block), "hash": self.block_hash}
        raise AssertionError(f"unexpected read {name} {arguments}")


class FlakySubtensor(FakeSubtensor):
    """A chain that fails the reads it was given and answers afterwards."""

    def __init__(
        self, metagraph: dict[str, Any], failures: list[BaseException] | None = None
    ) -> None:
        """Fix the answers and the failures of the chain."""
        super().__init__(metagraph)
        self.failures = list(failures or [])
        self.reads = 0

    def read(self, name: str, **arguments: object) -> object:
        """Fail with the first failure, then answer like the SDK 11."""
        self.reads += 1
        if self.failures:
            raise self.failures.pop(0)
        return super().read(name, **arguments)


class FlakyWeightsSubtensor:
    """A chain that fails the submissions it was given and answers afterwards."""

    def __init__(self, failures: list[BaseException] | None = None, block: int = 100) -> None:
        """Fix the failures and the block of the submission."""
        self.failures = list(failures or [])
        self.block = block
        self.submissions = 0

    def execute(self, intent: object, wallet: object) -> object:
        """Fail with the first failure, then answer with the block."""
        self.submissions += 1
        if self.failures:
            raise self.failures.pop(0)
        return SimpleNamespace(block=self.block)


class ConnectionClosedError(Exception):
    """A stand-in for the closed websocket of the SDK."""


class SdkError(Exception):
    """A stand-in for an error of the SDK that is not a connection failure."""


class FakeSubtensorFactory:
    """Hands out the prepared chains, in order, and remembers every network."""

    def __init__(self, subtensors: list[Any]) -> None:
        """Fix the chains that the factory hands out."""
        self.subtensors = list(subtensors)
        self.networks: list[str] = []

    def __call__(self, network: str) -> object:
        """Open the next chain of the list."""
        self.networks.append(network)
        return self.subtensors[len(self.networks) - 1]


def fake_set_weights(**arguments: object) -> dict[str, object]:
    """A stand-in for the intent of the SDK."""
    return dict(arguments)


def metagraph() -> dict[str, Any]:
    """The metagraph of two neurons, in the shape of the SDK 11."""
    return {
        "netuid": 7,
        "num_uids": 2,
        "tempo": 360,
        "weights_version": 2,
        "min_allowed_weights": 1,
        "commit_reveal_weights_enabled": True,
        "weights_rate_limit": 100,
        "hotkeys": ["5HotkeyOne", "5HotkeyTwo"],
        "coldkeys": ["5ColdkeyOne", "5ColdkeyTwo"],
        "axons": [
            {"ip": 167772161, "port": 8091, "ip_type": 4},
            {"ip": 0, "port": 0, "ip_type": 0},
        ],
        "validator_permit": [True, False],
        "total_stake": [10, 20],
        "last_update": [90, 40],
    }


def chain_of(subtensor: FakeSubtensor) -> SubtensorChain:
    """A live chain whose node is the fake."""
    chain = object.__new__(SubtensorChain)
    chain.network = "test"
    chain._wallet = None
    chain._subtensor = subtensor
    return chain


def chain_with(
    monkeypatch: pytest.MonkeyPatch, subtensors: list[Any]
) -> tuple[SubtensorChain, FakeSubtensorFactory]:
    """A live chain that opens the prepared chains instead of a node."""
    factory = FakeSubtensorFactory(subtensors)
    monkeypatch.setattr(
        chain_module,
        "bt",
        SimpleNamespace(Subtensor=factory, SetWeights=fake_set_weights),
    )
    chain = SubtensorChain("test", None)
    return chain, factory


def test_the_neurons_come_from_the_parallel_lists():
    neurons = _neurons(metagraph())

    assert [neuron["uid"] for neuron in neurons] == [0, 1]
    assert neurons[0] == {
        "uid": 0,
        "hotkey": "5HotkeyOne",
        "coldkey": "5ColdkeyOne",
        "axon": "10.0.0.1:8091",
        "validator_permit": True,
        "total_stake": 10,
    }
    assert neurons[1]["validator_permit"] is False


def test_an_axon_without_an_ip_serves_nothing():
    assert _axon({"ip": 0, "port": 0, "ip_type": 0}) is None
    assert _axon(None) is None


def test_an_ipv6_axon_is_bracketed():
    assert _axon({"ip": 1, "port": 8091, "ip_type": 6}) == "[::1]:8091"


def test_the_hyperparameters_are_top_level_keys():
    assert _hyperparameters(metagraph()) == {
        "weights_version": 2,
        "min_allowed_weights": 1,
        "commit_reveal_weights_enabled": True,
        "tempo": 360,
        "weights_rate_limit": 100,
    }


def test_the_block_hash_of_a_dict_carries_one_prefix():
    assert _block_hash(FakeSubtensor(metagraph()), 100) == "0xaa"


def test_the_snapshot_of_the_sdk_11_shape():
    chain = chain_of(FakeSubtensor(metagraph()))

    snapshot = chain.snapshot(7, [100])

    assert snapshot["block"] == 100
    assert snapshot["finalized_block"] == 98
    assert snapshot["block_hashes"] == {"100": "0xaa"}
    assert snapshot["neurons"][0]["axon"] == "10.0.0.1:8091"
    assert snapshot["hyperparameters"]["weights_version"] == 2
    assert snapshot["blocks_since_last_weights"] == {"0": 10, "1": 60}


def test_a_dead_connection_is_opened_again_and_the_snapshot_runs_again(monkeypatch):
    first = FlakySubtensor(metagraph(), [ConnectionClosedError("the websocket closed")])
    second = FlakySubtensor(metagraph())
    chain, factory = chain_with(monkeypatch, [first, second])

    snapshot = chain.snapshot(7, [100])

    assert snapshot["block"] == 100
    assert factory.networks == ["test", "test"]
    assert first.reads == 1
    assert second.reads == 2


def test_a_dead_connection_under_a_cause_is_opened_again(monkeypatch):
    failure = SdkError("the call failed")
    failure.__cause__ = ConnectionClosedError("the websocket closed")
    first = FlakySubtensor(metagraph(), [failure])
    second = FlakySubtensor(metagraph())
    chain, factory = chain_with(monkeypatch, [first, second])

    snapshot = chain.snapshot(7, [100])

    assert snapshot["block"] == 100
    assert factory.networks == ["test", "test"]


def test_a_dead_rpc_of_the_sdk_is_opened_again(monkeypatch):
    """The SDK of the chain wraps a socket that died into `RpcConnectionError`.

    Its detail names the blocks that were sent, so it holds no word of a broken
    connection: the name of the error is the only sign that the chain is gone.
    """
    first = FlakySubtensor(
        metagraph(),
        [
            RpcConnectionError(
                "RPC request failed after exhausting endpoint retries: "
                "sent 1000 (OK) ok; then received 1001 (going away) going away"
            )
        ],
    )
    second = FlakySubtensor(metagraph())
    chain, factory = chain_with(monkeypatch, [first, second])

    snapshot = chain.snapshot(7, [100])

    assert snapshot["block"] == 100
    assert factory.networks == ["test", "test"]
    assert first.reads == 1
    assert second.reads == 2


def test_a_snapshot_that_fails_twice_is_a_chain_error(monkeypatch):
    failure = ConnectionClosedError("the websocket closed")
    first = FlakySubtensor(metagraph(), [failure])
    second = FlakySubtensor(metagraph(), [failure])
    chain, factory = chain_with(monkeypatch, [first, second])

    with pytest.raises(ChainError):
        chain.snapshot(7, [100])

    assert factory.networks == ["test", "test"]
    assert second.reads == 1


def test_a_refused_snapshot_is_never_retried(monkeypatch):
    first = FlakySubtensor(metagraph(), [ValueError("the chain refused the read")])
    second = FlakySubtensor(metagraph())
    chain, factory = chain_with(monkeypatch, [first, second])

    with pytest.raises(ChainError):
        chain.snapshot(7, [100])

    assert factory.networks == ["test"]
    assert first.reads == 1
    assert second.reads == 0


def test_a_dead_connection_is_opened_again_and_the_weights_run_again(monkeypatch):
    first = FlakyWeightsSubtensor([ConnectionClosedError("the websocket closed")])
    second = FlakyWeightsSubtensor()
    chain, factory = chain_with(monkeypatch, [first, second])

    result = chain.set_weights(7, [0, 1], [0.5, 0.5], 3)

    assert result == {"ok": True, "block": 100}
    assert factory.networks == ["test", "test"]
    assert first.submissions == 1
    assert second.submissions == 1


def test_the_weights_that_fail_twice_are_a_chain_error(monkeypatch):
    failure = ConnectionClosedError("the websocket closed")
    first = FlakyWeightsSubtensor([failure])
    second = FlakyWeightsSubtensor([failure])
    chain, factory = chain_with(monkeypatch, [first, second])

    with pytest.raises(ChainError):
        chain.set_weights(7, [0, 1], [0.5, 0.5], 3)

    assert factory.networks == ["test", "test"]
    assert second.submissions == 1


def test_refused_weights_are_never_retried(monkeypatch):
    first = FlakyWeightsSubtensor([SdkError("the weights were rejected")])
    second = FlakyWeightsSubtensor()
    chain, factory = chain_with(monkeypatch, [first, second])

    with pytest.raises(ChainError):
        chain.set_weights(7, [0, 1], [0.5, 0.5], 3)

    assert factory.networks == ["test"]
    assert first.submissions == 1
    assert second.submissions == 0
