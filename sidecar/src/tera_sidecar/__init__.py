"""The Python sidecar of tera-subnet.

The sidecar holds the wallet and calls the Bittensor SDK. It answers the five commands of
the protocol and nothing else: no scoring, no guard, no policy
(Dokumentasi.md section 5.6).
"""

from __future__ import annotations

__all__ = ["PROTOCOL_VERSION"]

PROTOCOL_VERSION = 1
"""The version of the envelope; the value is 1."""
