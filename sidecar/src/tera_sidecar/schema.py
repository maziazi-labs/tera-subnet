"""The JSON Schema of the sidecar protocol (Dokumentasi.md section 5.6).

The schema lives in this module and is written to `docs/reference/sidecar-protocol.schema.json`.
The Python suite and the Rust suite both validate their frames against the committed file.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

SCHEMA_PATH = "docs/reference/sidecar-protocol.schema.json"
"""The file the schema lives in, relative to the root of the repository."""

SCHEMA_ID = "https://github.com/maziazi-labs/tera-subnet/blob/main/docs/reference/sidecar-protocol.schema.json"
"""The identifier of the schema document."""


def _object(properties: dict[str, Any], required: list[str]) -> dict[str, Any]:
    """One object of the schema."""
    return {
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": False,
    }


def protocol_schema() -> dict[str, Any]:
    """The JSON Schema of the sidecar protocol."""
    commands = ["ping", "sign_request", "verify_request", "sync_chain", "set_weights"]
    return {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": SCHEMA_ID,
        "title": "tera sidecar protocol",
        "description": ("The five commands of the sidecar protocol (Dokumentasi.md section 5.6)."),
        "oneOf": [{"$ref": "#/$defs/Request"}, {"$ref": "#/$defs/Response"}],
        "$defs": {
            "Request": _object(
                {
                    "v": {"const": 1},
                    "id": {"type": "integer", "minimum": 0},
                    "cmd": {"enum": commands},
                    "args": {"type": "object"},
                },
                ["v", "id", "cmd", "args"],
            ),
            "Response": {"oneOf": [{"$ref": "#/$defs/Success"}, {"$ref": "#/$defs/Failure"}]},
            "Success": _object(
                {
                    "v": {"const": 1},
                    "id": {"type": "integer", "minimum": 0},
                    "ok": {"const": True},
                    "result": {"type": "object"},
                },
                ["v", "id", "ok", "result"],
            ),
            "Failure": _object(
                {
                    "v": {"const": 1},
                    "id": {"type": "integer", "minimum": 0},
                    "ok": {"const": False},
                    "error": {"$ref": "#/$defs/Error"},
                },
                ["v", "id", "ok", "error"],
            ),
            "Error": _object(
                {"code": {"type": "string"}, "message": {"type": "string"}},
                ["code", "message"],
            ),
            "PingResult": _object(
                {
                    "sdk_version": {"type": "string"},
                    "network": {"type": "string"},
                    "hotkey_ss58": {"type": "string"},
                },
                ["sdk_version", "network", "hotkey_ss58"],
            ),
            "SignRequestArgs": _object(
                {
                    "method": {"type": "string"},
                    "target": {"type": "string"},
                    "body_b64": {"type": "string"},
                    "receiver_ss58": {"type": "string"},
                },
                ["method", "target", "body_b64", "receiver_ss58"],
            ),
            "SignRequestResult": _object({"headers": {"type": "object"}}, ["headers"]),
            "VerifyRequestArgs": _object(
                {
                    "method": {"type": "string"},
                    "target": {"type": "string"},
                    "headers": {"type": "object"},
                    "body_b64": {"type": "string"},
                },
                ["method", "target", "headers", "body_b64"],
            ),
            "VerifyRequestResult": _object({"hotkey_ss58": {"type": "string"}}, ["hotkey_ss58"]),
            "SyncChainArgs": _object(
                {
                    "netuid": {"type": "integer", "minimum": 0},
                    "block_hashes": {"type": "array", "items": {"type": "integer"}},
                    "trust_metagraph_senders": {"type": "boolean"},
                },
                ["netuid", "block_hashes", "trust_metagraph_senders"],
            ),
            "SyncChainResult": _object(
                {
                    "block": {"type": "integer"},
                    "finalized_block": {"type": "integer"},
                    "block_hashes": {"type": "object"},
                    "neurons": {"type": "array", "items": {"$ref": "#/$defs/Neuron"}},
                    "hyperparameters": {"$ref": "#/$defs/Hyperparameters"},
                    "blocks_since_last_weights": {"type": "object"},
                },
                [
                    "block",
                    "finalized_block",
                    "block_hashes",
                    "neurons",
                    "hyperparameters",
                    "blocks_since_last_weights",
                ],
            ),
            "SetWeightsArgs": _object(
                {
                    "netuid": {"type": "integer", "minimum": 0},
                    "uids": {"type": "array", "items": {"type": "integer"}},
                    "weights": {"type": "array", "items": {"type": "number"}},
                    "version_key": {"type": "integer"},
                },
                ["netuid", "uids", "weights", "version_key"],
            ),
            "SetWeightsResult": _object(
                {"ok": {"type": "boolean"}, "block": {"type": ["integer", "null"]}},
                ["ok", "block"],
            ),
            "Neuron": _object(
                {
                    "uid": {"type": "integer"},
                    "hotkey": {"type": "string"},
                    "coldkey": {"type": "string"},
                    "axon": {"type": ["string", "null"]},
                    "validator_permit": {"type": "boolean"},
                    "total_stake": {"type": "integer"},
                },
                ["uid", "hotkey", "coldkey", "axon", "validator_permit", "total_stake"],
            ),
            "Hyperparameters": _object(
                {
                    "weights_version": {"type": "integer"},
                    "min_allowed_weights": {"type": "integer"},
                    "commit_reveal_weights_enabled": {"type": "boolean"},
                    "tempo": {"type": "integer"},
                    "weights_rate_limit": {"type": "integer"},
                },
                [
                    "weights_version",
                    "min_allowed_weights",
                    "commit_reveal_weights_enabled",
                    "tempo",
                    "weights_rate_limit",
                ],
            ),
        },
    }


def render(schema: dict[str, Any]) -> str:
    """The text of the schema file."""
    return json.dumps(schema, indent=2, sort_keys=True) + "\n"


def write_schema(root: Path) -> Path:
    """Write the schema to its file under the root of the repository."""
    path = root / SCHEMA_PATH
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(render(protocol_schema()), encoding="utf-8")
    return path
