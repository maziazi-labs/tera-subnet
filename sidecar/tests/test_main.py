"""The entry point of the sidecar and the settings of section 6.9."""

from __future__ import annotations

from pathlib import Path

import pytest

from tera_sidecar import __main__ as entry


def test_the_network_comes_from_the_command_line(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("PGFIN_NETWORK", "finney")
    args = entry.build_parser().parse_args(["--network", "test"])
    assert entry._network(args) == "test"


def test_the_network_comes_from_the_environment(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("PGFIN_NETWORK", "test")
    args = entry.build_parser().parse_args([])
    assert entry._network(args) == "test"


def test_the_sidecar_starts_without_a_network(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("PGFIN_NETWORK", raising=False)
    args = entry.build_parser().parse_args([])
    with pytest.raises(SystemExit):
        entry._network(args)


def test_the_socket_comes_from_the_runtime_directory(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("PGFIN_RUNTIME_DIR", "/tmp/tera-runtime")
    args = entry.build_parser().parse_args([])
    assert entry._socket_path(args) == Path("/tmp/tera-runtime/sidecar.sock")


def test_the_socket_comes_from_the_command_line(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("PGFIN_RUNTIME_DIR", "/tmp/tera-runtime")
    args = entry.build_parser().parse_args(["--socket", "/tmp/other/sidecar.sock"])
    assert str(entry._socket_path(args)) == "/tmp/other/sidecar.sock"
