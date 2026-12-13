"""The read of the SDK 11 chain (Dokumentasi.md section 5.6).

`Subtensor.read("metagraph", ...)` answers a dict in `bittensor==11.3.11`: the nodes sit in
parallel lists and an axon is a dict with the packed `ip` and `ip_type`. These tests pin that
shape, so a change of the SDK fails here and not in the live check.
"""

from __future__ import annotations

from typing import Any

from tera_sidecar.chain import SubtensorChain, _axon, _block_hash, _hyperparameters, _neurons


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
