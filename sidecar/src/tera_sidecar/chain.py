"""The chain calls of the sidecar (Dokumentasi.md section 5.6).

`sync_chain` and `set_weights` are the only commands that touch the chain. The network is
fixed when the sidecar starts; there is no default. The tests use a fake chain, so no
test needs a node.
"""

from __future__ import annotations

from typing import Any, Protocol

import bittensor as bt


class ChainError(Exception):
    """A chain call that failed."""


class Chain(Protocol):
    """What the commands need from the chain."""

    def snapshot(self, netuid: int, block_hashes: list[int]) -> dict[str, Any]:
        """Return the state of a subnet and the hashes of the requested blocks."""

    def set_weights(
        self, netuid: int, uids: list[int], weights: list[float], version_key: int
    ) -> dict[str, Any]:
        """Submit the weights of a round."""


def _block_hash(subtensor: object, block: int) -> str:
    """The hash of one block, as the protocol carries it."""
    info = subtensor.read("block_info", block=block)
    return "0x" + str(info.hash)


def _neurons(metagraph: object) -> list[dict[str, Any]]:
    """The neurons of a subnet, as the protocol carries them."""
    neurons = []
    for neuron in metagraph.neurons:
        neurons.append(
            {
                "uid": int(neuron.uid),
                "hotkey": str(neuron.hotkey),
                "coldkey": str(neuron.coldkey),
                "axon": None if neuron.axon is None else str(neuron.axon),
                "validator_permit": bool(neuron.validator_permit),
                "total_stake": int(neuron.total_stake),
            }
        )
    return neurons


def _hyperparameters(metagraph: object) -> dict[str, Any]:
    """The hyperparameters of a subnet, as the protocol carries them."""
    raw = dict(metagraph.raw)
    return {
        "weights_version": int(raw.get("weights_version", 0)),
        "min_allowed_weights": int(raw.get("min_allowed_weights", 0)),
        "commit_reveal_weights_enabled": bool(raw.get("commit_reveal_weights_enabled", False)),
        "tempo": int(metagraph.tempo),
        "weights_rate_limit": int(raw.get("weights_rate_limit", 0)),
    }


class SubtensorChain:
    """The chain of the live sidecar."""

    def __init__(self, network: str, wallet: object) -> None:
        """Open the chain of one network with the wallet that signs the weights."""
        self.network = network
        """The network the chain is on."""
        self._wallet = wallet
        """The wallet that signs the weights."""
        self._subtensor = bt.Subtensor(network=network)

    def snapshot(self, netuid: int, block_hashes: list[int]) -> dict[str, Any]:
        """Return the state of a subnet and the hashes of the requested blocks.

        # Errors

        Raises `ChainError` when the chain does not answer.
        """
        try:
            metagraph = self._subtensor.read("metagraph", netuid=netuid)
            block = int(self._subtensor.block)
            finalized_block = int(self._subtensor.finalized_block)
            hashes = {str(number): _block_hash(self._subtensor, number) for number in block_hashes}
        except Exception as error:  # the chain raises many types
            raise ChainError(str(error)) from error
        return {
            "block": block,
            "finalized_block": finalized_block,
            "block_hashes": hashes,
            "neurons": _neurons(metagraph),
            "hyperparameters": _hyperparameters(metagraph),
            "blocks_since_last_weights": {
                str(neuron.uid): max(0, block - int(neuron.last_update))
                for neuron in metagraph.neurons
            },
        }

    def set_weights(
        self, netuid: int, uids: list[int], weights: list[float], version_key: int
    ) -> dict[str, Any]:
        """Submit the weights of a round.

        # Errors

        Raises `ChainError` when the chain rejects the weights.
        """
        intent = bt.SetWeights(
            netuid=netuid,
            uids=uids,
            weights=weights,
            version_key=version_key,
        )
        try:
            result = self._subtensor.execute(intent, self._wallet)
        except Exception as error:  # the chain raises many types
            raise ChainError(str(error)) from error
        block = getattr(result, "block", None)
        return {"ok": True, "block": None if block is None else int(block)}
