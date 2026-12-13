"""The signed requests of the protocol, handled by the SDK (Dokumentasi.md section 2.4).

The sidecar never signs or verifies a request itself: `bt.http_auth` does both, and the
sidecar only maps the failure of the SDK to the code of section 5.5.
"""

from __future__ import annotations

import bittensor as bt

AUTH_CODES: dict[str, str] = {
    "MalformedAuth": "AUTH_MALFORMED",
    "WrongReceiver": "AUTH_WRONG_RECEIVER",
    "StaleRequest": "AUTH_STALE",
    "ReplayedRequest": "AUTH_REPLAYED",
    "BadSignature": "AUTH_BAD_SIGNATURE",
}
"""The code of section 5.5 for every failure of the SDK."""


class AuthError(Exception):
    """A request that failed the signature check."""

    def __init__(self, code: str, message: str) -> None:
        """Keep the code of the failure and its message."""
        super().__init__(message)
        self.code = code
        """The code of the failure."""
        self.message = message
        """What happened, in words."""


def sign(
    wallet: object, method: str, target: str, body: bytes, receiver_ss58: str
) -> dict[str, str]:
    """Sign a request and return its headers.

    # Errors

    Raises `bittensor.BittensorError` when the wallet cannot sign.
    """
    headers = bt.http_auth.sign(
        wallet,
        method=method,
        path=target,
        body=body,
        receiver_ss58=receiver_ss58,
    )
    return {str(name): str(value) for name, value in headers.items()}


def verify(
    headers: dict[str, str],
    body: bytes,
    method: str,
    target: str,
    self_hotkey_ss58: str,
    now_ns: int | None = None,
) -> str:
    """Verify a request and return the hotkey of the sender.

    # Errors

    Raises `AuthError` when the request is malformed, signed for another receiver,
    outside the time window, replayed, or badly signed.
    """
    try:
        caller = bt.http_auth.verify(
            headers,
            body,
            method=method,
            path=target,
            self_hotkey_ss58=self_hotkey_ss58,
            now_ns=now_ns,
        )
    except bt.http_auth.AuthError as error:
        code = AUTH_CODES.get(type(error).__name__, "AUTH_BAD_SIGNATURE")
        raise AuthError(code, str(error)) from error
    return str(caller.hotkey_ss58)


def configure_verifier(self_hotkey_ss58: str, trusted_sender_schemes: dict[str, int]) -> None:
    """Pin the sender schemes of the metagraph snapshot (section 2.4, rule 2)."""
    bt.http_auth.configure_verifier(
        self_hotkey_ss58,
        trusted_sender_schemes=trusted_sender_schemes,
    )
