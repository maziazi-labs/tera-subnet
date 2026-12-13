"""The wire format of the protocol and the server that carries it (Dokumentasi.md section 5.6)."""

from __future__ import annotations

import json
import socket
import tempfile
import threading
from pathlib import Path
from typing import Any

import jsonschema
import pytest

from tera_sidecar.protocol import (
    MAX_LINE_BYTES,
    Error,
    ProtocolError,
    Request,
    decode_request,
    encode_error,
    encode_request,
    encode_result,
)
from tera_sidecar.schema import SCHEMA_PATH, protocol_schema, render
from tera_sidecar.server import Server

ROOT = Path(__file__).resolve().parents[2]
"""The root of the repository."""


def test_a_request_line_round_trips() -> None:
    request = Request(id=7, cmd="ping", args={})
    line = encode_request(request)
    assert line.endswith(b"\n")
    assert decode_request(line) == request


def test_a_line_that_is_not_json_is_a_protocol_error() -> None:
    with pytest.raises(ProtocolError):
        decode_request(b"not json\n")


def test_a_line_of_another_version_is_a_protocol_error() -> None:
    with pytest.raises(ProtocolError):
        decode_request(b'{"v":2,"id":1,"cmd":"ping","args":{}}\n')


def test_a_line_without_an_id_is_a_protocol_error() -> None:
    with pytest.raises(ProtocolError):
        decode_request(b'{"v":1,"cmd":"ping","args":{}}\n')


def test_a_line_that_is_too_long_is_a_protocol_error() -> None:
    with pytest.raises(ProtocolError):
        decode_request(b"x" * (MAX_LINE_BYTES + 1))


def test_the_result_and_the_failure_carry_the_id() -> None:
    result = json.loads(encode_result(7, {"ok": True}))
    assert result["id"] == 7
    assert result["ok"] is True
    failure = json.loads(encode_error(7, Error("AUTH_STALE", "too old")))
    assert failure["id"] == 7
    assert failure["ok"] is False
    assert failure["error"]["code"] == "AUTH_STALE"


def test_the_frames_match_the_committed_schema() -> None:
    schema = json.loads((ROOT / SCHEMA_PATH).read_text(encoding="utf-8"))
    frames = [
        json.loads(encode_request(Request(id=1, cmd="ping", args={}))),
        json.loads(encode_result(1, {"sdk_version": "11.3.11"})),
        json.loads(encode_error(1, Error("INTERNAL", "boom"))),
    ]
    for frame in frames:
        jsonschema.validate(frame, schema)


def test_the_committed_schema_is_the_one_of_the_module() -> None:
    committed = (ROOT / SCHEMA_PATH).read_text(encoding="utf-8")
    assert committed == render(protocol_schema())


def test_the_server_answers_one_request_per_connection() -> None:
    socket_path = _runtime()

    def handler(cmd: str, args: dict[str, Any]) -> tuple[dict[str, Any], Error | None]:
        if cmd == "ping":
            return {"network": "test"}, None
        return {}, Error("BAD_REQUEST", f"unknown command: {cmd}")

    server = Server(socket_path, handler)
    server.bind()
    worker = threading.Thread(target=lambda: [server.serve_one(), server.serve_one()], daemon=True)
    worker.start()
    try:
        answer = _ask(socket_path, b'{"v":1,"id":3,"cmd":"ping","args":{}}\n')
        assert json.loads(answer) == {
            "v": 1,
            "id": 3,
            "ok": True,
            "result": {"network": "test"},
        }
        failure = _ask(socket_path, b'{"v":1,"id":4,"cmd":"score","args":{}}\n')
        assert json.loads(failure)["error"]["code"] == "BAD_REQUEST"
        worker.join(timeout=5)
    finally:
        socket_path.unlink(missing_ok=True)


def test_the_socket_is_private() -> None:
    socket_path = _runtime()
    server = Server(socket_path, lambda cmd, args: ({}, None))
    bound = server.bind()
    try:
        assert socket_path.stat().st_mode & 0o777 == 0o600
        assert socket_path.parent.stat().st_mode & 0o777 == 0o700
    finally:
        bound.close()
        socket_path.unlink(missing_ok=True)


def _runtime() -> Path:
    """A short directory for the socket; the path of a Unix socket is short."""
    runtime = Path(tempfile.mkdtemp(prefix="tera-")) / "runtime"
    runtime.mkdir(mode=0o700)
    return runtime / "sidecar.sock"


def _ask(socket_path: Path, line: bytes) -> bytes:
    """Send one line to the socket and read the answer."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.connect(str(socket_path))
        client.sendall(line)
        with client.makefile("rb") as stream:
            return stream.readline()
