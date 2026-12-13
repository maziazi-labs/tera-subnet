/*
 * The scaffold fixtures of the two data routes.
 *
 * The measured run (CM-23) writes `benchmarks/results.json` and the chain snapshot writes
 * `benchmarks/network.json`. Until those files exist, the routes render these fixtures and say so
 * on the page. The numbers below are placeholders of the scaffold, not measurements: every page
 * that shows them carries a visible label.
 */
import type { BenchmarkResults, NetworkSnapshot } from './contract';
import { NOT_MEASURED } from './format';

export const FIXTURE_LABEL = 'Scaffold fixture';

export const fixtureBenchmarkResults: BenchmarkResults = {
  schema_version: '0.0.0-fixture',
  generated_at: NOT_MEASURED,
  image_digest: NOT_MEASURED,
  arch: 'linux/amd64',
  postgres_version: '16',
  tasks: [
    {
      task_id: 'tpch_q09_profit_measure',
      anchor: {
        buffers: 0,
        cost: 0,
        sql: '-- the wasteful plan of the fixture',
      },
      best: {
        sql: '-- the optimised plan of the fixture',
        indexes: [],
        buffers: 0,
        cost: 0,
        equivalent_on: { param_sets: 0, instances: 0 },
      },
      arms: [],
    },
  ],
};

export const fixtureNetworkSnapshot: NetworkSnapshot = {
  schema_version: '0.0.0-fixture',
  network: 'test',
  netuid: 0,
  taostats_url: 'https://taostats.io',
  snapshot_block: 0,
  snapshot_at: NOT_MEASURED,
  hyperparameters: {
    commit_reveal_weights_enabled: false,
    tempo: 0,
    max_allowed_uids: 0,
    yuma: 'v2',
  },
  ghcr_image: 'ghcr.io/maziazi-labs/tera-subnet',
  release_tag: NOT_MEASURED,
  neurons_count: 0,
};
