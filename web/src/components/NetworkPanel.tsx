import { useEffect, useState } from 'react';
import { readLiveNetwork } from '../data/chain';
import type { NetworkSnapshot } from '../data/contract';
import { NOT_MEASURED } from '../data/format';
import {
  canReadLive,
  isPlaceholderSnapshot,
  liveState,
  loadingState,
  snapshotState,
  NETWORK_METRICS,
  type NetworkMetric,
  type NetworkState,
} from '../data/network';

/** The label of every metric of the panel. */
const METRIC_LABELS: Record<NetworkMetric, string> = {
  netuid: 'Netuid',
  block: 'Block',
  tempo: 'tempo',
  max_allowed_uids: 'max_allowed_uids',
  commit_reveal_weights_enabled: 'commit_reveal_weights_enabled',
  neurons_count: 'Neurons',
};

export interface NetworkPanelProps {
  /** The snapshot of `benchmarks/network.json`, the fallback of the page. */
  readonly snapshot: NetworkSnapshot;
}

export interface NetworkPanelViewProps extends NetworkPanelProps {
  /** The state the panel draws. */
  readonly state: NetworkState;
}

function metricValue(state: NetworkState, metric: NetworkMetric, placeholder: boolean): string {
  const value = state.metrics?.[metric];
  if (value === undefined) {
    return '';
  }
  return placeholder ? NOT_MEASURED : String(value);
}

/** The skeleton of one metric, drawn while the page loads. */
function MetricSkeleton() {
  return (
    <div className="rounded-block border border-border p-5" data-testid="network-skeleton">
      <div className="h-4 w-32 animate-pulse rounded-control bg-surface-secondary" />
      <div className="mt-3 h-6 w-24 animate-pulse rounded-control bg-surface-secondary" />
    </div>
  );
}

/**
 * The panel of the /network page in one state. The state is a parameter, so the loading, the live,
 * and the fallback panel can be drawn without a browser.
 */
export function NetworkPanelView({ state, snapshot }: NetworkPanelViewProps) {
  const isLoading = state.phase === 'loading';
  const isLive = state.phase === 'live';
  // A placeholder file carries no measured value, so the panel says so instead of showing a zero.
  const placeholder = state.phase === 'snapshot' && isPlaceholderSnapshot(snapshot);

  return (
    <section aria-label="The network of the subnet">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
        {state.label ? (
          <span
            className={
              'rounded-control border px-2 py-1 font-mono text-xs ' +
              (isLive
                ? 'border-accent bg-surface text-accent'
                : 'border-border bg-surface-secondary text-ink-muted')
            }
          >
            {state.label}
          </span>
        ) : null}
        {state.taken_at ? (
          <span className="text-ink-muted">
            {isLive ? 'read at' : 'taken at'}{' '}
            <span className="font-mono">{state.taken_at}</span>
          </span>
        ) : null}
      </div>

      {state.notice ? (
        <p className="mt-3 text-sm text-ink-muted" data-testid="network-notice">
          {state.notice}
        </p>
      ) : null}

      {isLoading ? <p className="sr-only">Loading the values of the chain.</p> : null}

      <dl
        className="mt-8 grid gap-6 md:grid-cols-2"
        aria-busy={isLoading ? 'true' : 'false'}
        aria-live="polite"
      >
        {isLoading
          ? NETWORK_METRICS.map((metric) => (
              <MetricSkeleton key={metric} />
            ))
          : NETWORK_METRICS.map((metric) => (
              <div key={metric} className="rounded-block border border-border p-5">
                <dt className="font-semibold">
                  {metric === 'block' && !isLive ? 'Snapshot block' : METRIC_LABELS[metric]}
                </dt>
                <dd className="mt-1 font-mono">{metricValue(state, metric, placeholder)}</dd>
              </div>
            ))}
      </dl>

      <div className="mt-6 grid gap-6 md:grid-cols-2">
        <div className="rounded-block border border-border p-5">
          <p className="font-semibold">Taostats</p>
          <p className="mt-1">
            <a href={snapshot.taostats_url} className="text-accent underline">
              {snapshot.taostats_url}
            </a>
          </p>
        </div>
        <div className="rounded-block border border-border p-5">
          <p className="font-semibold">Yuma version</p>
          <p className="mt-1 font-mono">{snapshot.hyperparameters.yuma}</p>
        </div>
        <div className="rounded-block border border-border p-5">
          <p className="font-semibold">Container image</p>
          <p className="mt-1 font-mono break-all">{snapshot.ghcr_image}</p>
        </div>
        <div className="rounded-block border border-border p-5">
          <p className="font-semibold">Release tag</p>
          <p className="mt-1 font-mono">{snapshot.release_tag}</p>
        </div>
      </div>

      <p className="mt-6 text-sm text-ink-muted">
        The subnet settings above come from the file <code className="font-mono">benchmarks/network.json</code>.
        {isPlaceholderSnapshot(snapshot)
          ? ' The subnet settings above are placeholder values: the chain snapshot of the subnet is written once the subnet is registered on the testnet.'
          : null}
      </p>
    </section>
  );
}

/**
 * The island of the /network page. The server renders the snapshot, so a reader without
 * JavaScript sees the values of the file; the browser then reads the chain and shows the live
 * reading, or keeps the snapshot when the read does not answer.
 */
export default function NetworkPanel({ snapshot }: NetworkPanelProps) {
  const [state, setState] = useState<NetworkState>(() => snapshotState(snapshot));

  useEffect(() => {
    let cancelled = false;
    if (!canReadLive(snapshot)) {
      setState(
        snapshotState(
          snapshot,
          'The subnet is not registered on the testnet yet, so there is nothing to read live.',
        ),
      );
      return () => {
        cancelled = true;
      };
    }
    setState(loadingState());
    void readLiveNetwork(snapshot.netuid).then(
      (reading) => {
        if (!cancelled) {
          setState(
            liveState(
              { metrics: reading.metrics, at: reading.at },
              `Read from ${reading.sources.join(' and ')}.`,
            ),
          );
        }
      },
      (error: Error) => {
        if (!cancelled) {
          setState(
            snapshotState(snapshot, `The live read did not answer: ${error.message}. The snapshot is shown.`),
          );
        }
      },
    );
    return () => {
      cancelled = true;
    };
  }, [snapshot]);

  return <NetworkPanelView state={state} snapshot={snapshot} />;
}
