import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  REPO_ROOT,
  benchmarkResultsForPage,
  findRepositoryRoot,
  loadBenchmarkResults,
  loadNetworkSnapshot,
  networkSnapshotForPage,
} from '../src/data/load';

function repositoryWith(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), 'tera-web-'));
  mkdirSync(join(root, 'benchmarks'), { recursive: true });
  for (const [name, content] of Object.entries(files)) {
    writeFileSync(join(root, 'benchmarks', name), content, 'utf8');
  }
  return root;
}

const MEASURED_RESULTS = JSON.stringify({
  schema_version: '1.0.0',
  generated_at: '2026-12-12T00:00:00Z',
  provider: 'gemini',
  model: 'gemini-2.5-flash',
  image_digest: 'sha256:0f766e',
  arch: 'x86_64',
  postgres_version: '16',
  tasks: [
    {
      task_id: 'tpch_q18_large_volume',
      anchor: { buffers: 1000, cost: 2, sql: 'select 1' },
      best: {
        sql: 'select 2',
        indexes: ['create index on t (a)'],
        buffers: 250,
        cost: 1,
        equivalent_on: { param_sets: 3, instances: 2 },
      },
      arms: [],
    },
  ],
  summary: {
    arms: [],
    decision: {
      rule: 'arms 2 and 3 are approximately equal when their median reductions differ by less than 5 percentage points and the 95 percent bootstrap confidence intervals overlap',
      first_arm: 'agent_loop',
      second_arm: 'miners_best_of_n',
      approximately_equal: false,
      median_gap_points: 0,
      ci_overlap: false,
    },
  },
});

const MEASURED_NETWORK = JSON.stringify({
  schema_version: '1.0.0',
  network: 'test',
  netuid: 42,
  taostats_url: 'https://taostats.io',
  snapshot_block: 100,
  snapshot_at: '2026-12-12T00:00:00Z',
  hyperparameters: {
    commit_reveal_weights_enabled: true,
    tempo: 3600,
    max_allowed_uids: 64,
    yuma: 'v2',
  },
  ghcr_image: 'ghcr.io/maziazi-labs/tera-subnet',
  release_tag: 'v0.1.0',
  neurons_count: 3,
});

describe('the repository root', () => {
  it('is the folder that holds the benchmarks data of the repository', () => {
    expect(existsSync(join(REPO_ROOT, 'benchmarks'))).toBe(true);
    expect(existsSync(join(REPO_ROOT, 'Cargo.toml'))).toBe(true);
  });

  it('is found from a folder inside the repository', () => {
    const root = mkdtempSync(join(tmpdir(), 'tera-web-root-'));
    mkdirSync(join(root, 'benchmarks'), { recursive: true });
    mkdirSync(join(root, 'web', 'src'), { recursive: true });
    writeFileSync(join(root, 'Cargo.toml'), '[workspace]\n', 'utf8');
    expect(findRepositoryRoot(join(root, 'web', 'src'))).toBe(root);
  });
});

describe('the benchmark results loader', () => {
  it('is empty when the measured run has not written the file', () => {
    const state = loadBenchmarkResults(repositoryWith({}));
    expect(state.status).toBe('empty');
  });

  it('is an error when the file cannot be parsed', () => {
    const state = loadBenchmarkResults(repositoryWith({ 'results.json': '{ not json' }));
    expect(state.status).toBe('error');
  });

  it('is an error when the file holds no list of tasks', () => {
    const state = loadBenchmarkResults(repositoryWith({ 'results.json': '{"schema_version":"1"}' }));
    expect(state.status).toBe('error');
  });

  it('loads the measured results', () => {
    const state = loadBenchmarkResults(repositoryWith({ 'results.json': MEASURED_RESULTS }));
    expect(state.status).toBe('ok');
    if (state.status === 'ok') {
      expect(state.source).toBe('measured');
      expect(state.data.tasks).toHaveLength(1);
      expect(state.data.tasks[0]?.task_id).toBe('tpch_q18_large_volume');
    }
  });

  it('falls back to the scaffold fixture for the page', () => {
    const state = benchmarkResultsForPage(repositoryWith({}));
    expect(state.status).toBe('ok');
    if (state.status === 'ok') {
      expect(state.source).toBe('fixture');
      expect(state.data.tasks.length).toBeGreaterThan(0);
    }
  });
});

describe('the network snapshot loader', () => {
  it('is empty when the snapshot has not been written', () => {
    expect(loadNetworkSnapshot(repositoryWith({})).status).toBe('empty');
  });

  it('is an error when the file holds another network', () => {
    const state = loadNetworkSnapshot(
      repositoryWith({ 'network.json': '{"network":"mainnet","netuid":1}' }),
    );
    expect(state.status).toBe('error');
  });

  it('loads the measured snapshot', () => {
    const state = loadNetworkSnapshot(repositoryWith({ 'network.json': MEASURED_NETWORK }));
    expect(state.status).toBe('ok');
    if (state.status === 'ok') {
      expect(state.source).toBe('measured');
      expect(state.data.network).toBe('test');
      expect(state.data.netuid).toBe(42);
    }
  });

  it('falls back to the scaffold fixture for the page', () => {
    const state = networkSnapshotForPage(repositoryWith({}));
    expect(state.status).toBe('ok');
    if (state.status === 'ok') {
      expect(state.source).toBe('fixture');
      expect(state.data.network).toBe('test');
    }
  });
});
