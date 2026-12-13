"""The chain calls of the sidecar (Dokumentasi.md section 5.6).

`sync_chain` and `set_weights` are the only commands that touch the chain. The network is
fixed when the sidecar starts; there is no default. The tests use a fake chain, so no
test needs a node.
"""

from __future__ import annotations

import ipaddress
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
    if isinstance(info, dict):
        return str(info.get("hash") or "")
    return "0x" + str(info.hash)


def _axon(axon: object) -> str | None:
    """`ip:port` of a served axon, or None when the neuron serves nothing.

    The SDK 11 metagraph carries the axon as a dict with the packed `ip` and `ip_type`.
    """
    if not isinstance(axon, dict):
        return None
    ip = int(axon.get("ip") or 0)
    if not ip:
        return None
    port = int(axon.get("port") or 0)
    if int(axon.get("ip_type") or 4) == 6:
        return f"[{ipaddress.IPv6Address(ip)}]:{port}"
    return f"{ipaddress.IPv4Address(ip)}:{port}"


def _neurons(metagraph: dict[str, Any]) -> list[dict[str, Any]]:
    """The neurons of a subnet, as the protocol carries them."""
    axons = metagraph.get("axons") or []
    hotkeys = metagraph.get("hotkeys") or []
    coldkeys = metagraph.get("coldkeys") or []
    permits = metagraph.get("validator_permit") or []
    stakes = metagraph.get("total_stake") or []
    return [
        {
            "uid": uid,
            "hotkey": str(hotkeys[uid]),
            "coldkey": str(coldkeys[uid]),
            "axon": _axon(axons[uid]),
            "validator_permit": bool(permits[uid]),
            "total_stake": int(stakes[uid]),
        }
        for uid in range(int(metagraph.get("num_uids") or 0))
    ]


def _hyperparameters(metagraph: dict[str, Any]) -> dict[str, Any]:
    """The hyperparameters of a subnet, as the protocol carries them."""
    return {
        "weights_version": int(metagraph.get("weights_version") or 0),
        "min_allowed_weights": int(metagraph.get("min_allowed_weights") or 0),
        "commit_reveal_weights_enabled": bool(
            metagraph.get("commit_reveal_weights_enabled") or False
        ),
        "tempo": int(metagraph.get("tempo") or 0),
        "weights_rate_limit": int(metagraph.get("weights_rate_limit") or 0),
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
                str(uid): max(0, block - int(last_update))
                for uid, last_update in enumerate(metagraph.get("last_update") or [])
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
