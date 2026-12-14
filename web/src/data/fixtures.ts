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
        buffers: 12000,
        cost: 42000,
        sql: '-- the wasteful plan of the fixture\nselect sum(l_extendedprice * (1 - l_discount)) from lineitem',
      },
      best: {
        sql: '-- the rewritten plan of the fixture\nselect sum(l_extendedprice * (1 - l_discount)) from lineitem where l_shipdate = $1',
        indexes: [
          'create index concurrently lineitem_l_shipdate on lineitem (l_shipdate)',
        ],
        buffers: 6000,
        cost: 15000,
        equivalent_on: { param_sets: 4, instances: 12 },
      },
      arms: [
        {
          arm: 'one_shot_llm',
          n: 12,
          pct_equivalent: 41.7,
          median_reduction: 12.4,
          p90_reduction: 31,
          cost_usd: 0.41,
        },
        {
          arm: 'agent_loop',
          n: 12,
          pct_equivalent: 83.3,
          median_reduction: 38.2,
          p90_reduction: 57.5,
          cost_usd: 2.84,
        },
        {
          arm: 'miners_best_of_n',
          n: 12,
          pct_equivalent: 91.7,
          median_reduction: 44.4,
          p90_reduction: 66.2,
          cost_usd: 7.12,
        },
      ],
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
