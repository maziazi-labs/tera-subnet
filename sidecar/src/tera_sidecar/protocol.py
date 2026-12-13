"""The wire format of the sidecar protocol (Dokumentasi.md section 5.6).

One JSON object per line, UTF-8, at most 1 MiB per line. A request names a command and
its arguments; the answer repeats the id of the request and carries either a result or an
error. The socket is a Unix domain socket in a directory of mode 0700, the socket itself
has mode 0600, and one request is in flight per connection.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from typing import Any

PROTOCOL_VERSION = 1
"""The version of the envelope; the value is 1."""

MAX_LINE_BYTES = 1024 * 1024
"""The most bytes one line may carry."""


class ProtocolError(Exception):
    """A frame that does not follow the protocol."""


@dataclass(frozen=True)
class Request:
    """A request frame."""

    id: int
    """The number of the request; the answer repeats it."""

    cmd: str
    """The name of the command."""

    args: dict[str, Any]
    """The arguments of the command."""


@dataclass(frozen=True)
class Error:
    """The failure of a command."""

    code: str
    """The code of the failure."""

    message: str
    """What happened, in words."""


def decode_request(line: bytes) -> Request:
    """Parse one request line.

    # Errors

    Raises `ProtocolError` when the line is not a JSON object of the protocol.
    """
    if len(line) > MAX_LINE_BYTES:
        raise ProtocolError(f"the line is longer than {MAX_LINE_BYTES} bytes")
    try:
        frame = json.loads(line.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ProtocolError(f"the line is not JSON: {error}") from error
    if not isinstance(frame, dict):
        raise ProtocolError("the frame is not an object")
    if frame.get("v") != PROTOCOL_VERSION:
        raise ProtocolError(f"the frame is not version {PROTOCOL_VERSION}")
    request_id = frame.get("id")
    if not isinstance(request_id, int) or isinstance(request_id, bool):
        raise ProtocolError("the frame has no integer id")
    cmd = frame.get("cmd")
    if not isinstance(cmd, str) or not cmd:
        raise ProtocolError("the frame has no command")
    args = frame.get("args", {})
    if not isinstance(args, dict):
        raise ProtocolError("the arguments are not an object")
    return Request(id=request_id, cmd=cmd, args=args)


def encode_request(request: Request) -> bytes:
    """Write one request line."""
    frame = {"v": PROTOCOL_VERSION, "id": request.id, "cmd": request.cmd, "args": request.args}
    return _encode(frame)


def encode_result(request_id: int, result: dict[str, Any]) -> bytes:
    """Write one success line."""
    return _encode({"v": PROTOCOL_VERSION, "id": request_id, "ok": True, "result": result})


def encode_error(request_id: int, error: Error) -> bytes:
    """Write one failure line."""
    frame = {
        "v": PROTOCOL_VERSION,
        "id": request_id,
        "ok": False,
        "error": {"code": error.code, "message": error.message},
    }
    return _encode(frame)


def _encode(frame: dict[str, Any]) -> bytes:
    line = json.dumps(frame, separators=(",", ":"), sort_keys=True).encode("utf-8")
    if len(line) > MAX_LINE_BYTES:
        raise ProtocolError(f"the line is longer than {MAX_LINE_BYTES} bytes")
    return line + b"\n"
