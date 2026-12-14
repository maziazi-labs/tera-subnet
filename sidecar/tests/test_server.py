"""The concurrency of the Unix domain socket server (Dokumentasi.md section 5.6).

The client of the sidecar (`UdsSidecar`) keeps a pool of idle connections: the server must
answer a second connection while the first one is still open, or the pool deadlocks.
"""

from __future__ import annotations

import json
import socket
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

from tera_sidecar.protocol import Error
from tera_sidecar.server import Server

TIMEOUT_S = 10.0
"""How long a test waits for an answer before it fails."""


def test_the_server_answers_a_second_connection_while_the_first_is_open() -> None:
    """A pooled connection that stays open must not block the next one."""
    socket_path = _runtime()
    server = Server(socket_path, _handler)
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    worker.start()
    _wait_for_the_socket(socket_path)
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as first:
            first.connect(str(socket_path))
            first.sendall(_line(1))
            assert _read(first)["id"] == 1
            # The connection stays open, the way the pool of the client keeps it.

            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as second:
                second.connect(str(socket_path))
                second.sendall(_line(2))
                assert _read(second)["id"] == 2
    finally:
        socket_path.unlink(missing_ok=True)


def test_the_server_answers_concurrent_connections_at_the_same_time() -> None:
    """Every connection of a burst is answered, and none of them waits forever."""
    socket_path = _runtime()
    server = Server(socket_path, _handler)
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    worker.start()
    _wait_for_the_socket(socket_path)
    answers: list[dict[str, Any]] = []
    guard = threading.Lock()

    def ask(number: int) -> None:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
            client.settimeout(TIMEOUT_S)
            client.connect(str(socket_path))
            client.sendall(_line(number))
            answer = _read(client)
        with guard:
            answers.append(answer)

    workers = [threading.Thread(target=ask, args=(number,)) for number in range(8)]
    for one in workers:
        one.start()
    for one in workers:
        one.join(timeout=TIMEOUT_S)
    try:
        assert len(answers) == 8
        assert sorted(answer["id"] for answer in answers) == list(range(8))
    finally:
        socket_path.unlink(missing_ok=True)


def test_the_handler_of_two_connections_never_runs_at_the_same_time() -> None:
    """The lock of the server keeps the shared state of the sidecar safe."""
    socket_path = _runtime()
    running = 0
    peak = 0
    guard = threading.Lock()

    def handler(cmd: str, args: dict[str, Any]) -> tuple[dict[str, Any], Error | None]:
        nonlocal running, peak
        with guard:
            running += 1
            peak = max(peak, running)
        time.sleep(0.05)
        with guard:
            running -= 1
        return {"network": "test"}, None

    server = Server(socket_path, handler)
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    worker.start()
    _wait_for_the_socket(socket_path)

    def ask(number: int) -> None:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
            client.settimeout(TIMEOUT_S)
            client.connect(str(socket_path))
            client.sendall(_line(number))
            _read(client)

    workers = [threading.Thread(target=ask, args=(number,)) for number in range(4)]
    for one in workers:
        one.start()
    for one in workers:
        one.join(timeout=TIMEOUT_S)
    try:
        assert peak == 1
    finally:
        socket_path.unlink(missing_ok=True)


def _handler(cmd: str, args: dict[str, Any]) -> tuple[dict[str, Any], Error | None]:
    """The handler of the tests: every command answers with the network."""
    if cmd == "ping":
        return {"network": "test"}, None
    return {}, Error("BAD_REQUEST", f"unknown command: {cmd}")


def _line(number: int) -> bytes:
    """One request line of the protocol."""
    frame = {"v": 1, "id": number, "cmd": "ping", "args": {}}
    return json.dumps(frame, separators=(",", ":")).encode("utf-8") + b"\n"


def _read(client: socket.socket) -> dict[str, Any]:
    """Read one answer of the protocol."""
    with client.makefile("rb") as stream:
        line = stream.readline()
    return json.loads(line)


def _wait_for_the_socket(socket_path: Path) -> None:
    """Wait until the server has bound the socket."""
    deadline = time.monotonic() + TIMEOUT_S
    while not socket_path.exists():
        if time.monotonic() >= deadline:
            raise TimeoutError(f"the server did not bind {socket_path}")
        time.sleep(0.01)


def _runtime() -> Path:
    """A short directory for the socket; the path of a Unix socket is short."""
    runtime = Path(tempfile.mkdtemp(prefix="tera-")) / "runtime"
    runtime.mkdir(mode=0o700)
    return runtime / "sidecar.sock"
