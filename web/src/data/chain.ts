/*
 * The live read of the Bittensor testnet for the /network page (FRONTEND_SPEC.md section 5).
 *
 * Two sources answer, and both are named here so the page never claims more than it read:
 *
 *  - the chain RPC over a WebSocket, with the JSON-RPC method `chain_getHeader`, for the head
 *    block of the chain;
 *  - the Taostats API, `GET https://api.taostats.io/api/subnet/latest/v1?netuid=<netuid>`, for
 *    the parameters of the subnet.
 *
 * A read that does not answer throws, and the page falls back to the snapshot of
 * `benchmarks/network.json` under the label [TESTNET SNAPSHOT].
 */
import type { NetworkMetrics } from './network';

/** The public JSON-RPC endpoint of the Bittensor testnet. */
export const CHAIN_RPC_URL = 'wss://testnet.chain.opentensor.ai';

/** The Taostats endpoint that holds the parameters of a subnet. */
export const TAOSTATS_SUBNET_URL = 'https://api.taostats.io/api/subnet/latest/v1';

/**
 * The part of the WebSocket API the reader uses. The browser type satisfies it, and a test can
 * hand a stub instead.
 */
export interface RpcSocket {
  send(payload: string): void;
  close(): void;
  onmessage: ((event: { data: unknown }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  onclose: ((event: unknown) => void) | null;
}

export interface LiveReadOptions {
  /** The `fetch` of the browser, or a stub. */
  readonly fetchImpl?: typeof fetch;
  /** The opener of the WebSocket, or a stub. */
  readonly openSocket?: (url: string) => RpcSocket;
  /** How long the reader waits for an answer, in milliseconds. */
  readonly timeoutMs?: number;
}

/** A live reading of the chain, with the sources that answered. */
export interface LiveNetworkReading {
  readonly metrics: NetworkMetrics;
  /** When the sources reported the values, in ISO 8601. */
  readonly at: string;
  /** The sources that answered, for the line under the live marker. */
  readonly sources: readonly string[];
}

const DEFAULT_TIMEOUT_MS = 8000;

function defaultOpenSocket(url: string): RpcSocket {
  return new WebSocket(url) as unknown as RpcSocket;
}

function numberField(record: Record<string, unknown>, key: string): number {
  const value = record[key];
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw new Error(`the answer of the Taostats API holds no ${key}`);
  }
  return value;
}

function booleanField(record: Record<string, unknown>, key: string): boolean {
  const value = record[key];
  if (typeof value !== 'boolean') {
    throw new Error(`the answer of the Taostats API holds no ${key}`);
  }
  return value;
}

function stringField(record: Record<string, unknown>, key: string): string {
  const value = record[key];
  if (typeof value !== 'string' || value.length === 0) {
    throw new Error(`the answer of the Taostats API holds no ${key}`);
  }
  return value;
}

/**
 * The parameters of the subnet from the Taostats API. The endpoint answers a list of subnets; the
 * record of the asked netuid is the one the panel shows.
 */
export async function readSubnet(
  netuid: number,
  options: LiveReadOptions = {},
): Promise<{
  readonly metrics: NetworkMetrics;
  readonly at: string;
}> {
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const url = `${TAOSTATS_SUBNET_URL}?netuid=${netuid}`;
  let response: Response;
  try {
    response = await fetchImpl(url, {
      headers: { Accept: 'application/json' },
      signal: AbortSignal.timeout(timeoutMs),
    });
  } catch (error) {
    throw new Error(`the Taostats API did not answer: ${(error as Error).message}`);
  }
  if (!response.ok) {
    throw new Error(`the Taostats API answered ${response.status}`);
  }
  const body = (await response.json()) as { data?: unknown };
  if (!Array.isArray(body.data) || body.data.length === 0) {
    throw new Error('the Taostats API holds no record of the subnet');
  }
  // The endpoint answers a list of subnets, so the record of the asked netuid is the one that is
  // used; the record of another subnet would be read as ours.
  const records = body.data as Record<string, unknown>[];
  const record = records.find((entry) => entry.netuid === netuid);
  if (record === undefined) {
    throw new Error(`the Taostats API holds no record of the subnet ${netuid}`);
  }
  return {
    metrics: {
      netuid: numberField(record, 'netuid'),
      block: numberField(record, 'block_number'),
      tempo: numberField(record, 'tempo'),
      max_allowed_uids: numberField(record, 'max_neurons'),
      commit_reveal_weights_enabled: booleanField(record, 'commit_reveal_weights_enabled'),
      neurons_count: numberField(record, 'active_keys'),
    },
    at: stringField(record, 'timestamp'),
  };
}

/**
 * The head block of the chain from the chain RPC. The method is the JSON-RPC method of the
 * Substrate node, and the block number it answers is a hexadecimal string.
 */
export async function readChainHead(options: LiveReadOptions = {}): Promise<number> {
  const openSocket = options.openSocket ?? defaultOpenSocket;
  const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;

  return new Promise<number>((resolve, reject) => {
    let socket: RpcSocket;
    try {
      socket = openSocket(CHAIN_RPC_URL);
    } catch (error) {
      reject(new Error(`the chain RPC could not be opened: ${(error as Error).message}`));
      return;
    }

    const timer = setTimeout(() => {
      socket.close();
      reject(new Error('the chain RPC did not answer'));
    }, timeoutMs);

    const fail = (message: string): void => {
      clearTimeout(timer);
      socket.close();
      reject(new Error(message));
    };

    socket.onerror = () => fail('the chain RPC connection failed');
    socket.onclose = () => fail('the chain RPC closed the connection');
    socket.onmessage = (event) => {
      let payload: { id?: unknown; result?: { number?: unknown } };
      try {
        payload = JSON.parse(String(event.data)) as typeof payload;
      } catch {
        fail('the chain RPC answered with something that is not JSON');
        return;
      }
      if (payload.id !== 1) {
        return;
      }
      const number = payload.result?.number;
      if (typeof number !== 'string') {
        fail('the chain RPC answered without a block number');
        return;
      }
      const block = Number.parseInt(number, 16);
      if (!Number.isFinite(block)) {
        fail('the chain RPC answered with a block number that is not a number');
        return;
      }
      clearTimeout(timer);
      socket.close();
      resolve(block);
    };

    socket.send(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'chain_getHeader', params: [] }));
  });
}

/**
 * The live reading of the subnet: the parameters of the Taostats API and the head block of the
 * chain. The chain RPC is the extra source; when it does not answer, the block of the API is
 * shown and the reading stays live, because the parameters of the subnet came from the chain.
 */
export async function readLiveNetwork(
  netuid: number,
  options: LiveReadOptions = {},
): Promise<LiveNetworkReading> {
  const subnet = await readSubnet(netuid, options);
  const sources: string[] = ['the Taostats API'];
  let block = subnet.metrics.block;
  try {
    block = await readChainHead(options);
    sources.push('the chain RPC');
  } catch {
    // The head block of the chain is the extra value; the reading stays live without it.
  }
  return {
    metrics: { ...subnet.metrics, block },
    at: subnet.at,
    sources,
  };
}
