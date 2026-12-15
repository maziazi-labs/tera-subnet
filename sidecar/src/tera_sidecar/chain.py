"""The chain calls of the sidecar (Dokumentasi.md section 5.6).

`sync_chain` and `set_weights` are the only commands that touch the chain. The network is
fixed when the sidecar starts; there is no default. The tests use a fake chain, so no
test needs a node.
"""

from __future__ import annotations

import ipaddress
from collections.abc import Callable
from typing import Any, Protocol

import bittensor as bt

_TRANSPORT_ERROR_NAMES = frozenset(
    {
        "ConnectionClosed",
        "ConnectionClosedError",
        "ConnectionClosedOK",
        "ConnectTimeout",
        "InvalidMessage",
        "InvalidStatusCode",
        "ReadTimeout",
        "WebSocketException",
        "MaxRetriesExceeded",
        "RpcConnectionError",
    }
)
"""The names of the exceptions that mean a broken connection.

`websockets` is only an indirect dependency of `bittensor`, so the names of the
exceptions are matched instead of importing the package. The SDK of the chain wraps a
socket that died into `RpcConnectionError` and into `MaxRetriesExceeded`, and the
detail of that error names the blocks that were sent, so it holds no word of
`_TRANSPORT_WORDS`.
"""

_TRANSPORT_WORDS = ("websocket", "connection", "disconnect", "timed out", "not connected")
"""The words of a message that mean a broken connection."""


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


def _causes(error: BaseException) -> list[BaseException]:
    """The error and the errors that caused it."""
    chain: list[BaseException] = []
    current: BaseException | None = error
    while current is not None and current not in chain:
        chain.append(current)
        current = current.__cause__ or current.__context__
    return chain


def _is_transport_item(error: BaseException) -> bool:
    """Tell whether one error is a broken connection.

    A transport error is a socket error (`OSError`, `ConnectionError`, `TimeoutError`),
    an exception named like the ones of `websockets`, or an error whose message talks
    about a websocket, a connection or a disconnect.
    """
    if isinstance(error, (OSError, ConnectionError, TimeoutError)):
        return True
    if type(error).__name__ in _TRANSPORT_ERROR_NAMES:
        return True
    text = str(error).lower()
    return any(word in text for word in _TRANSPORT_WORDS)


def _is_transport_error(error: BaseException) -> bool:
    """Tell whether an error and its causes mean a broken connection.

    The causes are read too, because the SDK wraps the failure of the socket in an
    error of its own.
    """
    return any(_is_transport_item(item) for item in _causes(error))


class SubtensorChain:
    """The chain of the live sidecar."""

    def __init__(self, network: str, wallet: object) -> None:
        """Open the chain of one network with the wallet that signs the weights."""
        self.network = network
        """The network the chain is on."""
        self._wallet = wallet
        """The wallet that signs the weights."""
        self._subtensor = bt.Subtensor(network=network)

    def _reconnect(self) -> None:
        """Open the connection to the chain again.

        # Errors

        Raises `ChainError` when the chain cannot be opened.
        """
        try:
            self._subtensor = bt.Subtensor(network=self.network)
        except Exception as error:
            raise ChainError(str(error)) from error

    def _call(self, action: Callable[[object], object]) -> object:
        """Run the action on the chain and retry it once on a fresh connection.

        The connection of a long run dies when it stays idle for days. A transport
        error, a broken socket or a closed websocket, means that the connection is
        gone: the chain is opened again and the action runs a second time. Any other
        error, a rejected weight submission for example, is a refusal of the chain
        and is never retried.

        # Errors

        Raises `ChainError` when the action fails, and when it fails again after the
        chain was opened again.
        """
        try:
            return action(self._subtensor)
        except Exception as error:
            if not _is_transport_error(error):
                raise ChainError(str(error)) from error
        self._reconnect()
        try:
            return action(self._subtensor)
        except Exception as error:
            raise ChainError(str(error)) from error

    def _snapshot(self, subtensor: object, netuid: int, block_hashes: list[int]) -> dict[str, Any]:
        """Read the state of a subnet from one connection."""
        metagraph = subtensor.read("metagraph", netuid=netuid)
        block = int(subtensor.block)
        finalized_block = int(subtensor.finalized_block)
        hashes = {str(number): _block_hash(subtensor, number) for number in block_hashes}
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

    def snapshot(self, netuid: int, block_hashes: list[int]) -> dict[str, Any]:
        """Return the state of a subnet and the hashes of the requested blocks.

        A dead connection is opened again and the read runs a second time.

        # Errors

        Raises `ChainError` when the chain does not answer.
        """
        return self._call(lambda subtensor: self._snapshot(subtensor, netuid, block_hashes))

    def set_weights(
        self, netuid: int, uids: list[int], weights: list[float], version_key: int
    ) -> dict[str, Any]:
        """Submit the weights of a round.

        A dead connection is opened again and the submission runs a second time. A
        chain that refuses the weights is never retried.

        # Errors

        Raises `ChainError` when the chain rejects the weights.
        """
        intent = bt.SetWeights(
            netuid=netuid,
            uids=uids,
            weights=weights,
            version_key=version_key,
        )
        result = self._call(lambda subtensor: subtensor.execute(intent, self._wallet))
        block = getattr(result, "block", None)
        return {"ok": True, "block": None if block is None else int(block)}
