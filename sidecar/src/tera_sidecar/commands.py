"""The five commands of the sidecar protocol (Dokumentasi.md section 5.6).

The sidecar holds the wallet, calls the SDK, and answers. It has no scoring, no guard,
and no policy: the caller policy of section 6.2 lives in Rust.
"""

from __future__ import annotations

import base64
from typing import Any

import bittensor as bt

from . import auth
from .chain import Chain, ChainError
from .protocol import Error

COMMANDS = ("ping", "sign_request", "verify_request", "sync_chain", "set_weights")
"""The names of the five commands."""


class WeightsRejectedError(ChainError):
    """The chain refused the weights of a round (section 5.6).

    The command `set_weights` answers `WEIGHTS_REJECTED` with the message of the chain,
    so the caller reads why the chain refused the weights instead of a bare failure.
    """


class Sidecar:
    """The state of the sidecar: the wallet, the chain, and the verifier."""

    def __init__(self, wallet: object, chain: Chain, network: str) -> None:
        """Hold the wallet and the chain of one network."""
        self.wallet = wallet
        """The wallet that signs the requests."""
        self.chain = chain
        """The chain the sidecar reads and writes."""
        self.network = network
        """The network the chain is on."""

    @property
    def hotkey_ss58(self) -> str:
        """The hotkey of the wallet."""
        return str(self.wallet.hotkey.ss58_address)

    def dispatch(self, cmd: str, args: dict[str, Any]) -> tuple[dict[str, Any], Error | None]:
        """Run one command and return its result or its failure."""
        handler = {
            "ping": self._ping,
            "sign_request": self._sign_request,
            "verify_request": self._verify_request,
            "sync_chain": self._sync_chain,
            "set_weights": self._set_weights,
        }.get(cmd)
        if handler is None:
            return {}, Error("BAD_REQUEST", f"unknown command: {cmd}")
        try:
            return handler(args), None
        except auth.AuthError as failure:
            return {}, Error(failure.code, failure.message)
        except WeightsRejectedError as failure:
            return {}, Error("WEIGHTS_REJECTED", str(failure))
        except ChainError as failure:
            return {}, Error("INTERNAL", str(failure))
        except (KeyError, TypeError, ValueError) as failure:
            return {}, Error("BAD_REQUEST", str(failure))

    def _ping(self, args: dict[str, Any]) -> dict[str, Any]:
        """Answer with the version of the SDK, the network, and the hotkey."""
        return {
            "sdk_version": str(bt.__version__),
            "network": self.network,
            "hotkey_ss58": self.hotkey_ss58,
        }

    def _sign_request(self, args: dict[str, Any]) -> dict[str, Any]:
        """Sign a request and return its headers."""
        body = base64.b64decode(_text(args, "body_b64"), validate=True)
        headers = auth.sign(
            self.wallet,
            _text(args, "method"),
            _text(args, "target"),
            body,
            _text(args, "receiver_ss58"),
        )
        return {"headers": headers}

    def _verify_request(self, args: dict[str, Any]) -> dict[str, Any]:
        """Verify a request and return the hotkey of the sender."""
        body = base64.b64decode(_text(args, "body_b64"), validate=True)
        headers = args.get("headers")
        if not isinstance(headers, dict):
            raise TypeError("headers must be an object")
        hotkey = auth.verify(
            {str(name): str(value) for name, value in headers.items()},
            body,
            _text(args, "method"),
            _text(args, "target"),
            self.hotkey_ss58,
        )
        return {"hotkey_ss58": hotkey}

    def _sync_chain(self, args: dict[str, Any]) -> dict[str, Any]:
        """Read the state of a subnet and, on request, pin the sender schemes."""
        netuid = _integer(args, "netuid")
        blocks = args.get("block_hashes", [])
        if not isinstance(blocks, list) or not all(isinstance(item, int) for item in blocks):
            raise TypeError("block_hashes must be a list of integers")
        trust = bool(args.get("trust_metagraph_senders", False))
        snapshot = self.chain.snapshot(netuid, [int(item) for item in blocks])
        if trust:
            schemes = {
                str(neuron["hotkey"]): int(bt.CRYPTO_SR25519) for neuron in snapshot["neurons"]
            }
            auth.configure_verifier(self.hotkey_ss58, schemes)
        return snapshot

    def _set_weights(self, args: dict[str, Any]) -> dict[str, Any]:
        """Submit the weights of a round.

        A chain that refuses the weights answers `WEIGHTS_REJECTED` with the message of
        the chain, so the caller reads why the chain refused them.
        """
        netuid, uids, weights, version_key = _weight_arguments(args)
        try:
            return self.chain.set_weights(netuid, uids, weights, version_key)
        except ChainError as failure:
            raise WeightsRejectedError(str(failure)) from failure


def _weight_arguments(args: dict[str, Any]) -> tuple[int, list[int], list[float], int]:
    """The arguments of the command `set_weights`."""
    netuid = _integer(args, "netuid")
    uids = args.get("uids")
    weights = args.get("weights")
    if not isinstance(uids, list) or not all(isinstance(item, int) for item in uids):
        raise TypeError("uids must be a list of integers")
    if not isinstance(weights, list) or not all(_is_number(item) for item in weights):
        raise TypeError("weights must be a list of numbers")
    if len(uids) != len(weights):
        raise ValueError("uids and weights must have the same length")
    return (
        netuid,
        [int(item) for item in uids],
        [float(item) for item in weights],
        _integer(args, "version_key"),
    )


def _is_number(value: object) -> bool:
    """Whether a value is a number and not a boolean."""
    return isinstance(value, int | float) and not isinstance(value, bool)


def _text(args: dict[str, Any], name: str) -> str:
    """One text argument of a command."""
    value = args.get(name)
    if not isinstance(value, str):
        raise TypeError(f"{name} must be a string")
    return value


def _integer(args: dict[str, Any], name: str) -> int:
    """One integer argument of a command."""
    value = args.get(name)
    if not isinstance(value, int) or isinstance(value, bool):
        raise TypeError(f"{name} must be an integer")
    return value
