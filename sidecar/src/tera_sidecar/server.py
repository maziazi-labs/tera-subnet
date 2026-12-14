"""The Unix domain socket server of the sidecar (Dokumentasi.md section 5.6).

The socket lives in a directory of mode 0700 and has mode 0600. One request is in flight
per connection: the server reads one line, answers it, and closes the connection.

Every connection is answered by its own thread, so that the pool of the client
(`UdsSidecar`) never waits behind a connection it keeps open. The handler is called under
one lock, because it shares the wallet, the chain, and the nonce store of the verifier.
"""

from __future__ import annotations

import os
import socket
import threading
from collections.abc import Callable
from pathlib import Path
from typing import Any

from .protocol import (
    MAX_LINE_BYTES,
    Error,
    ProtocolError,
    decode_request,
    encode_error,
    encode_result,
)

Handler = Callable[[str, dict[str, Any]], "tuple[dict[str, Any], Error | None]"]
"""What the server calls for one command."""


class Server:
    """The server of the sidecar."""

    def __init__(self, socket_path: Path, handler: Handler) -> None:
        """Listen on one socket path and answer with one handler."""
        self._socket_path = socket_path
        """The path of the socket."""
        self._handler = handler
        """The handler of one command."""
        self._server: socket.socket | None = None
        """The listening socket, once the server is bound."""
        self._lock = threading.Lock()
        """The lock of the handler: the wallet, the chain, and the nonce store are shared."""
        self._workers: list[threading.Thread] = []
        """The threads of the connections that are still open."""

    def bind(self) -> socket.socket:
        """Create the socket and listen on it."""
        parent = self._socket_path.parent
        parent.mkdir(parents=True, exist_ok=True)
        os.chmod(parent, 0o700)
        if self._socket_path.exists():
            self._socket_path.unlink()
        server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        server.bind(str(self._socket_path))
        os.chmod(self._socket_path, 0o600)
        server.listen(16)
        self._server = server
        return server

    def serve_forever(self) -> None:
        """Answer requests until the process is stopped."""
        server = self.bind()
        try:
            while True:
                connection, _ = server.accept()
                self._start(connection)
        finally:
            server.close()
            if self._socket_path.exists():
                self._socket_path.unlink()

    def serve_one(self) -> None:
        """Answer one request of one connection and return."""
        if self._server is None:
            raise RuntimeError("the server is not bound")
        connection, _ = self._server.accept()
        with connection:
            self._handle(connection)

    def _start(self, connection: socket.socket) -> None:
        """Answer one connection in its own thread."""
        worker = threading.Thread(target=self._serve, args=(connection,), daemon=True)
        self._workers = [worker for worker in self._workers if worker.is_alive()]
        self._workers.append(worker)
        worker.start()

    def _serve(self, connection: socket.socket) -> None:
        """Answer the requests of one connection, one at a time."""
        with connection:
            self._handle(connection)

    def _handle(self, connection: socket.socket) -> None:
        """Answer the requests of one connection, one at a time."""
        with connection.makefile("rb") as stream:
            while True:
                line = stream.readline(MAX_LINE_BYTES + 1)
                if not line:
                    return
                try:
                    request = decode_request(line)
                except ProtocolError as error:
                    connection.sendall(encode_error(0, Error("BAD_REQUEST", str(error))))
                    return
                with self._lock:
                    result, failure = self._handler(request.cmd, request.args)
                if failure is None:
                    connection.sendall(encode_result(request.id, result))
                else:
                    connection.sendall(encode_error(request.id, failure))
