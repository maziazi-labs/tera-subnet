/*
 * The three states of the /network page (FRONTEND_SPEC.md section 5): the loading skeletons, the
 * live reading, and the fallback that shows the snapshot of `benchmarks/network.json` under the
 * label [TESTNET SNAPSHOT].
 */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { NetworkPanelView } from '../src/components/NetworkPanel';
import { readChainHead, readLiveNetwork, readSubnet, type RpcSocket } from '../src/data/chain';
import type { NetworkSnapshot } from '../src/data/contract';
import {
  LIVE_LABEL,
  NETWORK_METRICS,
  SNAPSHOT_LABEL,
  canReadLive,
  liveState,
  loadingState,
  snapshotState,
  type NetworkMetrics,
  type NetworkState,
} from '../src/data/network';

/** A snapshot with measured values, as the chain snapshot job writes it. */
const measuredSnapshot: NetworkSnapshot = {
  schema_version: '1.0.0',
  network: 'test',
  netuid: 42,
  taostats_url: 'https://taostats.io/subnets/42',
  snapshot_block: 1234,
  snapshot_at: '2026-12-13T10:00:00Z',
  hyperparameters: {
    commit_reveal_weights_enabled: true,
    tempo: 360,
    max_allowed_uids: 256,
    yuma: 'v2',
  },
  ghcr_image: 'ghcr.io/maziazi-labs/tera-subnet',
  release_tag: 'v0.1.0',
  neurons_count: 64,
};

const liveMetrics: NetworkMetrics = {
  netuid: 42,
  block: 5678,
  tempo: 360,
  max_allowed_uids: 256,
  commit_reveal_weights_enabled: true,
  neurons_count: 70,
};

function render(state: NetworkState, snapshot: NetworkSnapshot = measuredSnapshot): string {
  return renderToStaticMarkup(createElement(NetworkPanelView, { state, snapshot }));
}

/** A socket that answers one JSON-RPC request with the given payload. */
function stubSocket(payload: unknown): RpcSocket {
  const socket: RpcSocket = {
    send() {
      queueMicrotask(() => {
        socket.onmessage?.({ data: JSON.stringify(payload) });
      });
    },
    close() {},
    onmessage: null,
    onerror: null,
    onclose: null,
  };
  return socket;
}

describe('the loading state', () => {
  it('holds no value and no label', () => {
    const state = loadingState();
    expect(state.phase).toBe('loading');
    expect(state.metrics).toBeNull();
    expect(state.label).toBeNull();
    expect(state.taken_at).toBeNull();
  });

  it('draws a skeleton block for every metric', () => {
    const markup = render(loadingState());
    const skeletons = markup.match(/data-testid="network-skeleton"/g) ?? [];
    expect(skeletons).toHaveLength(NETWORK_METRICS.length);
    expect(markup).toContain('aria-busy="true"');
  });
});

describe('the live state', () => {
  it('carries the live marker and the values of the reading', () => {
    const state = liveState({ metrics: liveMetrics, at: '2026-12-13T10:05:00Z' });
    expect(state.phase).toBe('live');
    expect(state.label).toBe(LIVE_LABEL);
    expect(state.metrics).toEqual(liveMetrics);
    expect(state.taken_at).toBe('2026-12-13T10:05:00Z');
  });

  it('shows the live marker, the values, and the Taostats link', () => {
    const markup = render(liveState({ metrics: liveMetrics, at: '2026-12-13T10:05:00Z' }));
    expect(markup).toContain(LIVE_LABEL);
    expect(markup).not.toContain(SNAPSHOT_LABEL);
    expect(markup).toContain('5678');
    expect(markup).toContain('70');
    expect(markup).toContain('https://taostats.io/subnets/42');
  });
});

describe('the fallback state', () => {
  it('carries the snapshot label and the time the snapshot was taken', () => {
    const state = snapshotState(measuredSnapshot);
    expect(state.phase).toBe('snapshot');
    expect(state.label).toBe(SNAPSHOT_LABEL);
    expect(state.taken_at).toBe('2026-12-13T10:00:00Z');
    expect(state.metrics?.tempo).toBe(360);
    expect(state.metrics?.max_allowed_uids).toBe(256);
    expect(state.metrics?.commit_reveal_weights_enabled).toBe(true);
    expect(state.metrics?.neurons_count).toBe(64);
    expect(state.metrics?.block).toBe(1234);
  });

  it('shows the snapshot label, the values of the file, and the time it was taken', () => {
    const markup = render(snapshotState(measuredSnapshot));
    expect(markup).toContain(SNAPSHOT_LABEL);
    expect(markup).not.toContain(LIVE_LABEL);
    expect(markup).toContain('2026-12-13T10:00:00Z');
    expect(markup).toContain('360');
    expect(markup).toContain('256');
  });

  it('says that the values are not measured when the file holds placeholders', () => {
    const placeholder: NetworkSnapshot = {
      ...measuredSnapshot,
      schema_version: '0.0.0-placeholder',
      netuid: 0,
      snapshot_block: 0,
      snapshot_at: '2026-12-13T00:00:00Z',
      hyperparameters: {
        commit_reveal_weights_enabled: false,
        tempo: 0,
        max_allowed_uids: 0,
        yuma: 'v2',
      },
      neurons_count: 0,
    };
    const markup = render(snapshotState(placeholder), placeholder);
    expect(markup).toContain(SNAPSHOT_LABEL);
    expect(markup).toContain('not measured yet');
    expect(markup).toContain('registered on the testnet');
  });

  it('says that the values are not measured when the file does not exist yet', () => {
    const fixture: NetworkSnapshot = {
      ...measuredSnapshot,
      schema_version: '0.0.0-fixture',
      netuid: 0,
      snapshot_block: 0,
      snapshot_at: 'not measured yet',
      hyperparameters: {
        commit_reveal_weights_enabled: false,
        tempo: 0,
        max_allowed_uids: 0,
        yuma: 'v2',
      },
      neurons_count: 0,
    };
    const markup = render(snapshotState(fixture), fixture);
    expect(markup).toContain(SNAPSHOT_LABEL);
    expect(markup).toContain('not measured yet');
  });

  it('reads the chain only when the snapshot holds a netuid of the subnet', () => {
    const placeholder: NetworkSnapshot = {
      ...measuredSnapshot,
      schema_version: '0.0.0-placeholder',
    };
    expect(canReadLive(measuredSnapshot)).toBe(true);
    expect(canReadLive(placeholder)).toBe(false);
  });
});

describe('the live read', () => {
  const taostatsAnswer = {
    data: [
      {
        netuid: 42,
        block_number: 5678,
        timestamp: '2026-12-13T10:05:00Z',
        tempo: 360,
        max_neurons: 256,
        active_keys: 70,
        commit_reveal_weights_enabled: true,
      },
    ],
  };

  it('reads the parameters of the subnet from the Taostats API', async () => {
    const fetchImpl: typeof fetch = async () =>
      new Response(JSON.stringify(taostatsAnswer), { status: 200 });
    const reading = await readSubnet(42, { fetchImpl });
    expect(reading.metrics).toEqual(liveMetrics);
    expect(reading.at).toBe('2026-12-13T10:05:00Z');
  });

  it('refuses the record of another subnet', async () => {
    const fetchImpl: typeof fetch = async () =>
      new Response(
        JSON.stringify({ data: [{ ...taostatsAnswer.data[0], netuid: 7 }] }),
        { status: 200 },
      );
    await expect(readSubnet(42, { fetchImpl })).rejects.toThrow(
      'the Taostats API holds no record of the subnet 42',
    );
  });

  it('reads the head block of the chain from the chain RPC', async () => {
    const openSocket = () =>
      stubSocket({ jsonrpc: '2.0', id: 1, result: { number: '0x15f2' } });
    const block = await readChainHead({ openSocket });
    expect(block).toBe(5618);
  });

  it('fails when the chain RPC does not answer', async () => {
    const openSocket = () => {
      const socket: RpcSocket = {
        send() {},
        close() {},
        onmessage: null,
        onerror: null,
        onclose: null,
      };
      queueMicrotask(() => socket.onerror?.({}));
      return socket;
    };
    await expect(readChainHead({ openSocket, timeoutMs: 50 })).rejects.toThrow(
      'the chain RPC connection failed',
    );
  });

  it('fails when the Taostats API does not answer, so the page falls back to the snapshot', async () => {
    const fetchImpl: typeof fetch = async () => new Response('', { status: 401 });
    await expect(readLiveNetwork(42, { fetchImpl })).rejects.toThrow('the Taostats API answered 401');
  });

  it('keeps the reading live when only the chain RPC does not answer', async () => {
    const fetchImpl: typeof fetch = async () =>
      new Response(JSON.stringify(taostatsAnswer), { status: 200 });
    const openSocket = () => {
      const socket: RpcSocket = {
        send() {},
        close() {},
        onmessage: null,
        onerror: null,
        onclose: null,
      };
      queueMicrotask(() => socket.onerror?.({}));
      return socket;
    };
    const reading = await readLiveNetwork(42, { fetchImpl, openSocket, timeoutMs: 50 });
    expect(reading.metrics).toEqual(liveMetrics);
    expect(reading.sources).toEqual(['the Taostats API']);
  });
});
