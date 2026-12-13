/*
 * The states of the /network page (FRONTEND_SPEC.md section 5):
 *
 *  - loading: a skeleton block for every metric;
 *  - live: the values read from the chain, with a visible live marker and the Taostats link;
 *  - fallback: the snapshot of `benchmarks/network.json` under the label [TESTNET SNAPSHOT],
 *    with the time the snapshot was taken.
 *
 * The module is pure: a state is built from data and never from I/O, so the three states can be
 * checked without a browser and without a network.
 */
import type { NetworkSnapshot } from './contract';

/** The label the fallback carries, written as the specification writes it. */
export const SNAPSHOT_LABEL = '[TESTNET SNAPSHOT]';

/** The marker of the live reading. */
export const LIVE_LABEL = '[LIVE]';

export type NetworkPhase = 'loading' | 'live' | 'snapshot';

/** The values of the chain that the panel shows. */
export interface NetworkMetrics {
  readonly netuid: number;
  readonly block: number;
  readonly tempo: number;
  readonly max_allowed_uids: number;
  readonly commit_reveal_weights_enabled: boolean;
  readonly neurons_count: number;
}

/**
 * The metrics of the panel, in the order they are shown. The loading state draws one skeleton per
 * entry, so a metric cannot be missing from the skeletons.
 */
export const NETWORK_METRICS = [
  'netuid',
  'block',
  'tempo',
  'max_allowed_uids',
  'commit_reveal_weights_enabled',
  'neurons_count',
] as const;

export type NetworkMetric = (typeof NETWORK_METRICS)[number];

/** A live reading of the chain. */
export interface LiveReading {
  readonly metrics: NetworkMetrics;
  /** When the chain reported the values, in ISO 8601. */
  readonly at: string;
}

export interface NetworkState {
  readonly phase: NetworkPhase;
  /** The visible marker of the state: the live marker, the snapshot label, or nothing while loading. */
  readonly label: string | null;
  /** The values, or `null` while the page is loading. */
  readonly metrics: NetworkMetrics | null;
  /** When the shown values were taken. */
  readonly taken_at: string | null;
  /** Why the page fell back to the snapshot, when it did. */
  readonly notice: string | null;
}

/** The loading state: no value yet, one skeleton per metric. */
export function loadingState(): NetworkState {
  return { phase: 'loading', label: null, metrics: null, taken_at: null, notice: null };
}

/** The live state: the values read from the chain, with the live marker. */
export function liveState(reading: LiveReading, notice: string | null = null): NetworkState {
  return {
    phase: 'live',
    label: LIVE_LABEL,
    metrics: reading.metrics,
    taken_at: reading.at,
    notice,
  };
}

/**
 * The fallback state: the snapshot of `benchmarks/network.json` under the label
 * [TESTNET SNAPSHOT], with the time the snapshot was taken.
 */
export function snapshotState(snapshot: NetworkSnapshot, notice: string | null = null): NetworkState {
  return {
    phase: 'snapshot',
    label: SNAPSHOT_LABEL,
    metrics: {
      netuid: snapshot.netuid,
      block: snapshot.snapshot_block,
      tempo: snapshot.hyperparameters.tempo,
      max_allowed_uids: snapshot.hyperparameters.max_allowed_uids,
      commit_reveal_weights_enabled: snapshot.hyperparameters.commit_reveal_weights_enabled,
      neurons_count: snapshot.neurons_count,
    },
    taken_at: snapshot.snapshot_at,
    notice,
  };
}

/**
 * Whether the snapshot holds placeholder values. The file is written by the chain snapshot job;
 * until the subnet is registered on the testnet it carries a schema version that says so, and the
 * scaffold fixture of the build says the same. The page says it instead of showing a zero as a
 * measured value.
 */
export function isPlaceholderSnapshot(snapshot: NetworkSnapshot): boolean {
  return snapshot.schema_version.endsWith('-placeholder') || snapshot.schema_version.endsWith('-fixture');
}

/**
 * Whether the page may read the chain. A placeholder snapshot holds no netuid of the subnet, and
 * the netuid of another subnet would be read as ours, so the page stays on the snapshot.
 */
export function canReadLive(snapshot: NetworkSnapshot): boolean {
  return !isPlaceholderSnapshot(snapshot);
}
