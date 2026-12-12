"""The entry point of the sidecar: `python -m tera_sidecar --socket ... --network ...`.

The settings come from the environment of section 6.9 (`PGFIN_NETWORK`, `PGFIN_WALLET_NAME`,
`PGFIN_HOTKEY`, `PGFIN_WALLET_PATH`, `PGFIN_RUNTIME_DIR`); the command line overrides them. The
network has no default: the sidecar starts only when it is told which network it is on. The
wallet password is read by the SDK from `BT_WALLET_PASSWORD_FILE` only.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path

import bittensor as bt

from .chain import SubtensorChain
from .commands import Sidecar
from .server import Server

SOCKET_NAME = "sidecar.sock"
"""The name of the socket inside the runtime directory."""


def build_parser() -> argparse.ArgumentParser:
    """The command line of the sidecar."""
    parser = argparse.ArgumentParser(
        prog="tera-sidecar",
        description="The Python sidecar of tera-subnet: five commands, no policy.",
    )
    parser.add_argument("--socket", type=Path, help="path of the Unix socket")
    parser.add_argument(
        "--network",
        help="the network of the chain: test, finney, or local",
    )
    parser.add_argument("--wallet-name", help="name of the wallet")
    parser.add_argument("--hotkey", help="name of the hotkey")
    parser.add_argument("--wallet-path", help="directory of the wallets")
    return parser


def _socket_path(args: argparse.Namespace) -> Path:
    """The path of the socket: the command line, or the runtime directory."""
    if args.socket is not None:
        return args.socket
    runtime = os.environ.get("PGFIN_RUNTIME_DIR")
    if not runtime:
        raise SystemExit("tera-sidecar: no socket: set --socket or PGFIN_RUNTIME_DIR")
    return Path(runtime) / SOCKET_NAME


def _network(args: argparse.Namespace) -> str:
    """The network of the chain: the command line, or the environment."""
    network = args.network or os.environ.get("PGFIN_NETWORK")
    if not network:
        raise SystemExit("tera-sidecar: no network: set --network or PGFIN_NETWORK")
    return network


def main(argv: Sequence[str] | None = None) -> int:
    """Start the sidecar and answer until the process is stopped."""
    args = build_parser().parse_args(argv)
    network = _network(args)
    wallet = bt.Wallet(
        name=args.wallet_name or os.environ.get("PGFIN_WALLET_NAME", "default"),
        hotkey=args.hotkey or os.environ.get("PGFIN_HOTKEY", "default"),
        path=args.wallet_path
        or os.environ.get("PGFIN_WALLET_PATH")
        or str(Path.home() / ".bittensor" / "wallets"),
    )
    chain = SubtensorChain(network, wallet)
    sidecar = Sidecar(wallet, chain, network)
    Server(_socket_path(args), sidecar.dispatch).serve_forever()
    return 0


if __name__ == "__main__":
    sys.exit(main())
