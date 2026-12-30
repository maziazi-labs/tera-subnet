#!/usr/bin/env bash
# The live check of the walking skeleton on the Bittensor testnet.
#
# Specification: Dokumentasi.md section 11.5. Work lane: lane:chain. Built by CM-05.
#
# Usage:
#   scripts/check_testnet.sh --skeleton
#   scripts/check_testnet.sh --soak
#
# The check needs the owner actions of issue #28: a wallet for the miner and one for
# the validator, a subnet registered on the testnet with a start-call, and the
# hyperparameters of section 2.6. Without them the check stops at the first step
# that needs the chain and says which owner action is missing.
#
# The check prints the evidence the acceptance asks for: one signed validator to
# miner round trip through two sidecars, and one set_weights accepted on the testnet.
#
# The mode soak asks the miners of the metagraph, so it needs a subnet with at least
# three distinct miner endpoints, it walks the rounds of the chain instead of calling
# the validator ten times in one block, and it waits for the reveal of the weights.
# Every call of the validator carries --once, so one process plays one round.
#
# The password of a wallet never goes on the command line; set BT_WALLET_PASSWORD_FILE
# when the wallets of the check have one.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${TERA_BIN_DIR:-$REPO_ROOT/target/release}"

NETWORK="${PGFIN_NETWORK:-test}"
NETUID="${PGFIN_NETUID:-}"
MINER_WALLET="${PGFIN_MINER_WALLET_NAME:-miner}"
VALIDATOR_WALLET="${PGFIN_VALIDATOR_WALLET_NAME:-validator}"
WALLET_PATH="${PGFIN_WALLET_PATH:-$HOME/.bittensor/wallets}"
MINER_BIND="${PGFIN_MINER_BIND:-0.0.0.0}"
MINER_PORT="${PGFIN_MINER_PORT:-8091}"
MINER_IP="${PGFIN_MINER_IP:-}"
MINER_RUNTIME_DIR="${PGFIN_MINER_RUNTIME_DIR:-/tmp/tera-miner}"
VALIDATOR_RUNTIME_DIR="${PGFIN_VALIDATOR_RUNTIME_DIR:-/tmp/tera-validator}"
WAIT_REVEAL="${PGFIN_WAIT_REVEAL:-}"

MODE=""
MINER_PID=""
MINER_SIDECAR_PID=""
VALIDATOR_SIDECAR_PID=""

log() { printf '%s\n' "$*"; }
fail() {
    printf 'check_testnet: %s\n' "$*" >&2
    exit 1
}

usage() {
    awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "${BASH_SOURCE[0]}"
    exit 0
}

cleanup() {
    for pid in "$VALIDATOR_SIDECAR_PID" "$MINER_PID" "$MINER_SIDECAR_PID"; do
        if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
        fi
    done
}
trap cleanup EXIT

while [ $# -gt 0 ]; do
    case "$1" in
        --skeleton) MODE="skeleton" ;;
        --soak) MODE="soak" ;;
        --help | -h) usage ;;
        *) fail "unknown argument $1" ;;
    esac
    shift
done

[ -n "$MODE" ] || MODE="skeleton"
case "$MODE" in
    skeleton | soak) ;;
    *) fail "unknown mode $MODE" ;;
esac

# The soak waits for the reveal of the weights, so the reveal is verified by default in
# that mode. The skeleton keeps the old default and waits only when the operator asks.
if [ -z "$WAIT_REVEAL" ]; then
    if [ "$MODE" = "soak" ]; then
        WAIT_REVEAL="${PGFIN_SOAK_WAIT_REVEAL:-900}"
    else
        WAIT_REVEAL=0
    fi
fi

log "check_testnet: mode $MODE, network $NETWORK"
[ -n "$NETUID" ] || fail "PGFIN_NETUID is not set; the subnet of the check is unknown"

# ---------------------------------------------------------------------------
# 1. The tools.
# ---------------------------------------------------------------------------
log "check_testnet: step 1, the tools"
command -v btcli >/dev/null 2>&1 || fail "btcli is not installed; the check needs the btcli of the SDK v11"
command -v uv >/dev/null 2>&1 || fail "uv is not installed; the sidecars run through uv"
command -v jq >/dev/null 2>&1 || fail "jq is not installed; the check reads the chain with jq"
command -v curl >/dev/null 2>&1 || fail "curl is not installed; the check reads /healthz with curl"

BTCLI_VERSION="$(btcli --version 2>&1 | head -1 || true)"
case "$BTCLI_VERSION" in
    *"11."*) log "check_testnet: btcli $BTCLI_VERSION" ;;
    *)
        log "check_testnet: warning: the specification pins the btcli of the SDK v11, this one says: $BTCLI_VERSION"
        log "check_testnet: warning: the chain reads below may not work; the validator checks the chain itself"
        ;;
esac

# ---------------------------------------------------------------------------
# 2. The chain: the subnet, the start-call, and the hyperparameters.
# ---------------------------------------------------------------------------
log "check_testnet: step 2, the state of the subnet $NETUID on $NETWORK"

read_hyperparameter() {
    local name="$1" json="$2"
    printf '%s' "$json" | jq -r --arg name "$name" '
        [ .. | objects | select(has($name)) | .[$name] ] | .[0] // empty
    '
}

# The state of the subnet. An unregistered netuid has no state at all, and a
# registered one without a start-call is not started yet: the chain reads the
# hyperparameters of every netuid, so they alone do not prove the registration.
SUBNET_JSON="$(btcli query subnet --netuid "$NETUID" -n "$NETWORK" --json 2>/dev/null || true)"
SUBNET_STATE="$(printf '%s' "$SUBNET_JSON" | jq -r '.state // ""' 2>/dev/null || true)"
SUBNET_STATE="$(printf '%s' "$SUBNET_STATE" | tr '[:upper:]' '[:lower:]')"
SUBNET_STATE="${SUBNET_STATE##*.}"
case "$SUBNET_STATE" in
    started) log "check_testnet: the subnet $NETUID is started on $NETWORK" ;;
    "")
        fail "the subnet $NETUID does not answer on $NETWORK; register it, wait for the activation delay, and run the start-call first (owner action #28)"
        ;;
    *)
        fail "the subnet $NETUID is in the state $SUBNET_STATE; run the start-call first (owner action #28)"
        ;;
esac

HYPERPARAMETERS="$(btcli query subnet-hyperparameters --netuid "$NETUID" -n "$NETWORK" --json 2>/dev/null || true)"
[ -n "$HYPERPARAMETERS" ] \
    || fail "the hyperparameters of the subnet $NETUID are not readable on $NETWORK"

COMMIT_REVEAL="$(read_hyperparameter commit_reveal_weights_enabled "$HYPERPARAMETERS")"
case "$COMMIT_REVEAL" in
    true | True | 1) log "check_testnet: commit_reveal_weights_enabled is true" ;;
    "") log "check_testnet: warning: the chain does not publish commit_reveal_weights_enabled through btcli" ;;
    *) fail "commit_reveal_weights_enabled is $COMMIT_REVEAL; the chain would refuse the weights" ;;
esac

TEMPO="$(read_hyperparameter tempo "$HYPERPARAMETERS")"
[ -n "$TEMPO" ] && log "check_testnet: tempo is $TEMPO"
WEIGHTS_RATE_LIMIT="$(read_hyperparameter weights_rate_limit "$HYPERPARAMETERS")"
[ -n "$WEIGHTS_RATE_LIMIT" ] && log "check_testnet: weights_rate_limit is $WEIGHTS_RATE_LIMIT"
MIN_ALLOWED_WEIGHTS="$(read_hyperparameter min_allowed_weights "$HYPERPARAMETERS")"
[ -n "$MIN_ALLOWED_WEIGHTS" ] && log "check_testnet: min_allowed_weights is $MIN_ALLOWED_WEIGHTS"
WEIGHTS_VERSION="$(read_hyperparameter weights_version "$HYPERPARAMETERS")"
[ -n "$WEIGHTS_VERSION" ] && log "check_testnet: weights_version is $WEIGHTS_VERSION"

# The soak asks the miners of the metagraph, so the metagraph must hold at least three
# distinct endpoints. A subnet with one miner proves the round trip, not a subnet.
if [ "$MODE" = "soak" ]; then
    MIN_ENDPOINTS="${PGFIN_SOAK_MIN_ENDPOINTS:-3}"
    METAGRAPH="$(btcli query metagraph --netuid "$NETUID" -n "$NETWORK" --json 2>/dev/null || true)"
    ENDPOINTS="$(printf '%s' "$METAGRAPH" | jq -r '
        [ .axons[]? | select((.ip // 0) != 0) | "\(.ip):\(.port // 0)" ] | unique | length
    ' 2>/dev/null || printf '0')"
    [ -n "$ENDPOINTS" ] || ENDPOINTS=0
    log "check_testnet: the metagraph of the subnet $NETUID holds $ENDPOINTS distinct miner endpoints"
    [ "$ENDPOINTS" -ge "$MIN_ENDPOINTS" ] \
        || fail "the metagraph of the subnet $NETUID holds $ENDPOINTS distinct miner endpoints, the soak needs at least $MIN_ENDPOINTS"
fi

# ---------------------------------------------------------------------------
# 3. The binaries.
# ---------------------------------------------------------------------------
log "check_testnet: step 3, the binaries"
if [ ! -x "$BIN_DIR/tera-miner" ] || [ ! -x "$BIN_DIR/tera-validator" ]; then
    log "check_testnet: cargo build --release -p tera-miner -p tera-validator"
    (cd "$REPO_ROOT" && cargo build --release -p tera-miner -p tera-validator)
fi
[ -x "$BIN_DIR/tera-miner" ] || fail "tera-miner is not built"
[ -x "$BIN_DIR/tera-validator" ] || fail "tera-validator is not built"

# ---------------------------------------------------------------------------
# 4. The sidecars and the miner.
# ---------------------------------------------------------------------------
log "check_testnet: step 4, the sidecar and the miner"

mkdir -p "$MINER_RUNTIME_DIR" "$VALIDATOR_RUNTIME_DIR"
chmod 700 "$MINER_RUNTIME_DIR" "$VALIDATOR_RUNTIME_DIR"

MINER_SOCKET="$MINER_RUNTIME_DIR/sidecar.sock"
VALIDATOR_SOCKET="$VALIDATOR_RUNTIME_DIR/sidecar.sock"
rm -f "$MINER_SOCKET" "$VALIDATOR_SOCKET"

(cd "$REPO_ROOT/sidecar" && exec uv run python -m tera_sidecar \
    --socket "$MINER_SOCKET" \
    --network "$NETWORK" \
    --wallet-name "$MINER_WALLET" \
    --wallet-path "$WALLET_PATH") &
MINER_SIDECAR_PID=$!

wait_for_socket() {
    local socket="$1" pid="$2" waited=0
    while [ "$waited" -lt 120 ]; do
        if [ -S "$socket" ]; then
            return 0
        fi
        if ! kill -0 "$pid" 2>/dev/null; then
            fail "the sidecar of $socket stopped before it answered"
        fi
        sleep 1
        waited=$((waited + 1))
    done
    fail "the sidecar of $socket did not answer within 120 s"
}

wait_for_socket "$MINER_SOCKET" "$MINER_SIDECAR_PID"
log "check_testnet: the sidecar of the miner listens on $MINER_SOCKET"

PGFIN_NETWORK="$NETWORK" \
PGFIN_NETUID="$NETUID" \
PGFIN_RUNTIME_DIR="$MINER_RUNTIME_DIR" \
PGFIN_BIND="$MINER_BIND:$MINER_PORT" \
PGFIN_PORT="$MINER_PORT" \
PGFIN_STRATEGY="echo" \
    "$BIN_DIR/tera-miner" >/tmp/tera-miner.log 2>&1 &
MINER_PID=$!

waited=0
while [ "$waited" -lt 60 ]; do
    if curl -fsS "http://127.0.0.1:$MINER_PORT/healthz" >/dev/null 2>&1; then
        break
    fi
    if ! kill -0 "$MINER_PID" 2>/dev/null; then
        cat /tmp/tera-miner.log >&2 || true
        fail "the miner stopped before it answered"
    fi
    sleep 1
    waited=$((waited + 1))
done
curl -fsS "http://127.0.0.1:$MINER_PORT/healthz" >/dev/null \
    || fail "the miner did not answer on /healthz within 60 s"
log "check_testnet: the miner answers on http://127.0.0.1:$MINER_PORT/healthz"

# ---------------------------------------------------------------------------
# 5. The sidecar and the validator: the round trip and the weights.
# ---------------------------------------------------------------------------
log "check_testnet: step 5, the sidecar and the validator"

(cd "$REPO_ROOT/sidecar" && exec uv run python -m tera_sidecar \
    --socket "$VALIDATOR_SOCKET" \
    --network "$NETWORK" \
    --wallet-name "$VALIDATOR_WALLET" \
    --wallet-path "$WALLET_PATH") &
VALIDATOR_SIDECAR_PID=$!

wait_for_socket "$VALIDATOR_SOCKET" "$VALIDATOR_SIDECAR_PID"
log "check_testnet: the sidecar of the validator listens on $VALIDATOR_SOCKET"

if [ -n "$MINER_IP" ]; then
    MINER_TARGET="$MINER_IP:$MINER_PORT"
    export PGFIN_ALLOW_PRIVATE_MINERS="${PGFIN_ALLOW_PRIVATE_MINERS:-0}"
else
    MINER_TARGET="127.0.0.1:$MINER_PORT"
    export PGFIN_ALLOW_PRIVATE_MINERS=1
fi
log "check_testnet: the validator asks the miner on $MINER_TARGET"

set +e
run_validator() {
    local status=0
    PGFIN_NETWORK="$NETWORK" \
    PGFIN_NETUID="$NETUID" \
    PGFIN_RUNTIME_DIR="$VALIDATOR_RUNTIME_DIR" \
    PGFIN_TARGET="$MINER_TARGET" \
    PGFIN_MINER_TIMEOUT_MS="${PGFIN_MINER_TIMEOUT_MS:-30000}" \
        "$BIN_DIR/tera-validator" --once 2>&1 | tee -a /tmp/tera-validator.log
    status="${PIPESTATUS[0]}"
    return "$status"
}

: >/tmp/tera-validator.log
if ! run_validator; then
    set -e
    fail "the validator failed; the round trip or the weights did not go through"
fi
set -e

grep -q "signed round trip" /tmp/tera-validator.log \
    || fail "the validator did not print a signed round trip"
grep -q "set_weights accepted" /tmp/tera-validator.log \
    || fail "the validator did not print an accepted set_weights"

log "check_testnet: the signed round trip and the accepted set_weights are printed above"

if [ "$MODE" = "soak" ]; then
    rounds="${PGFIN_SOAK_ROUNDS:-10}"
    min_rounds="${PGFIN_SOAK_MIN_ROUNDS:-3}"
    round_timeout="${PGFIN_SOAK_ROUND_TIMEOUT:-3600}"
    poll="${PGFIN_SOAK_POLL_SECONDS:-30}"
    log "check_testnet: step 5b, the soak of $rounds rounds over at least $min_rounds distinct rounds"
    previous_round=0
    distinct=0
    attempt=1
    while [ "$attempt" -le "$rounds" ]; do
        waited=0
        current_round=""
        while :; do
            set +e
            run_validator >/dev/null
            status="$?"
            set -e
            [ "$status" -eq 0 ] \
                || fail "the round $attempt of the soak failed"
            current_round="$(sed -n 's/.*the chain is in the round \([0-9][0-9]*\).*/\1/p' /tmp/tera-validator.log | tail -1)"
            [ -n "$current_round" ] \
                || fail "the validator did not print the round of the chain"
            if [ "$current_round" -gt "$previous_round" ]; then
                break
            fi
            [ "$waited" -lt "$round_timeout" ] \
                || fail "the chain stayed in the round $current_round for more than $round_timeout s"
            log "check_testnet: the chain is still in the round $current_round, waiting for the next one"
            sleep "$poll"
            waited=$((waited + poll))
        done
        previous_round="$current_round"
        distinct=$((distinct + 1))
        log "check_testnet: the round $current_round of the chain is through, $distinct of $rounds"
        attempt=$((attempt + 1))
    done
    [ "$distinct" -ge "$min_rounds" ] \
        || fail "the soak covered $distinct distinct rounds of the chain, at least $min_rounds are needed"
    log "check_testnet: the soak covered $distinct distinct rounds of the chain"
fi

# ---------------------------------------------------------------------------
# 6. The reveal of the weights, after one tempo.
# ---------------------------------------------------------------------------
if [ "$WAIT_REVEAL" -gt 0 ]; then
    log "check_testnet: step 6, the reveal of the weights, up to $WAIT_REVEAL s"
    waited=0
    revealed=0
    while [ "$waited" -lt "$WAIT_REVEAL" ]; do
        weights="$(btcli query weights --netuid "$NETUID" -n "$NETWORK" --json 2>/dev/null || true)"
        if [ -n "$weights" ] && printf '%s' "$weights" | jq -e 'length > 0' >/dev/null 2>&1; then
            revealed=1
            break
        fi
        sleep 10
        waited=$((waited + 10))
    done
    [ "$revealed" -eq 1 ] || fail "the weights were not revealed within $WAIT_REVEAL s"
    revealed_entries="$(printf '%s' "$weights" | jq -r 'length' 2>/dev/null || printf '0')"
    log "check_testnet: the weights are revealed, $revealed_entries entries"
else
    log "check_testnet: step 6 skipped; set PGFIN_WAIT_REVEAL to the number of seconds to wait for the reveal"
fi

log "check_testnet: OK"
