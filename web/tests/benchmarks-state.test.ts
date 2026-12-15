/*
 * The three states of the /benchmarks page (FRONTEND_SPEC.md section 5): the loaded page with
 * the measured tasks, the empty page when the run has written no task, and the error page when
 * the measured file cannot be read.
 */
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  ARM_LABELS,
  armSummaries,
  benchmarksView,
  indexDdl,
  indexStatements,
  plannerCostReduction,
  selectTask,
  usesConcurrently,
} from '../src/data/benchmarks';
import type { BenchmarkResults } from '../src/data/contract';
import { loadBenchmarkResults } from '../src/data/load';

const MEASURED: BenchmarkResults = {
  schema_version: '1.0.0',
  generated_at: '2026-12-12T00:00:00Z',
  provider: 'gemini',
  model: 'gemini-2.5-flash',
  image_digest: 'sha256:0f766e',
  arch: 'x86_64',
  postgres_version: '16',
  tasks: [
    {
      task_id: 'tpch_q09_profit_measure',
      anchor: { buffers: 12000, cost: 42000, sql: 'select 1' },
      best: {
        sql: 'select 2',
        indexes: ['create index concurrently lineitem_a on lineitem (l_shipdate)'],
        buffers: 6000,
        cost: 15000,
        equivalent_on: { param_sets: 4, instances: 12 },
      },
      arms: [
        {
          arm: 'one_shot_llm',
          n: 12,
          model: 'gemini-2.5-flash',
          pct_equivalent: 41.7,
          median_reduction: 12.4,
          p90_reduction: 31,
          median_reduction_ci: [8.1, 16.7],
          cost_usd: 0.41,
          tokens: 12000,
        },
        {
          arm: 'agent_loop',
          n: 12,
          model: 'gemini-2.5-flash',
          pct_equivalent: 83.3,
          median_reduction: 38.2,
          p90_reduction: 57.5,
          median_reduction_ci: [31.4, 45.0],
          cost_usd: 2.84,
          tokens: 84000,
        },
        {
          arm: 'miners_best_of_n',
          n: 12,
          model: 'gemini-2.5-flash',
          pct_equivalent: 91.7,
          median_reduction: 44.4,
          p90_reduction: 66.2,
          median_reduction_ci: [36.9, 51.9],
          cost_usd: 7.12,
          tokens: 210000,
        },
      ],
    },
    {
      task_id: 'tpch_q18_large_volume',
      anchor: { buffers: 9000, cost: 31000, sql: 'select 3' },
      best: {
        sql: 'select 4',
        indexes: ['create index concurrently orders_b on orders (o_orderdate)'],
        buffers: 4500,
        cost: 12000,
        equivalent_on: { param_sets: 2, instances: 8 },
      },
      arms: [],
    },
  ],
  summary: {
    arms: [
      {
        arm: 'one_shot_llm',
        n: 12,
        model: 'gemini-2.5-flash',
        pct_equivalent: 41.7,
        median_reduction: 12.4,
        p90_reduction: 31,
        median_reduction_ci: [8.1, 16.7],
        cost_usd: 0.41,
        tokens: 12000,
      },
      {
        arm: 'agent_loop',
        n: 12,
        model: 'gemini-2.5-flash',
        pct_equivalent: 83.3,
        median_reduction: 38.2,
        p90_reduction: 57.5,
        median_reduction_ci: [31.4, 45.0],
        cost_usd: 2.84,
        tokens: 84000,
      },
      {
        arm: 'miners_best_of_n',
        n: 12,
        model: 'gemini-2.5-flash',
        pct_equivalent: 91.7,
        median_reduction: 44.4,
        p90_reduction: 66.2,
        median_reduction_ci: [36.9, 51.9],
        cost_usd: 7.12,
        tokens: 210000,
      },
    ],
    decision: {
      rule: 'arms 2 and 3 are approximately equal when their median reductions differ by less than 5 percentage points and the 95 percent bootstrap confidence intervals overlap',
      first_arm: 'agent_loop',
      second_arm: 'miners_best_of_n',
      approximately_equal: false,
      median_gap_points: 6.2,
      ci_overlap: true,
    },
  },
};

function repositoryWith(content: string | undefined): string {
  const root = mkdtempSync(join(tmpdir(), 'tera-web-benchmarks-'));
  mkdirSync(join(root, 'benchmarks'), { recursive: true });
  if (content !== undefined) {
    writeFileSync(join(root, 'benchmarks', 'results.json'), content, 'utf8');
  }
  return root;
}

describe('the state of the benchmarks page', () => {
  it('is loaded when the measured file holds tasks', () => {
    const raw = loadBenchmarkResults(repositoryWith(JSON.stringify(MEASURED)));
    const view = benchmarksView(raw);
    expect(view.phase).toBe('loaded');
    expect(view.source).toBe('measured');
    expect(view.tasks).toHaveLength(2);
  });

  it('is empty when the measured file holds no task', () => {
    const raw = loadBenchmarkResults(repositoryWith(JSON.stringify({ ...MEASURED, tasks: [] })));
    const view = benchmarksView(raw);
    expect(view.phase).toBe('empty');
    expect(view.message.length).toBeGreaterThan(0);
  });

  it('is empty when the measured run has not written the file', () => {
    const raw = loadBenchmarkResults(repositoryWith(undefined));
    const view = benchmarksView(raw);
    expect(view.phase).toBe('empty');
    expect(view.source).toBe('fixture');
  });

  it('is an error when the measured file cannot be read', () => {
    const raw = loadBenchmarkResults(repositoryWith('{ not json'));
    const view = benchmarksView(raw);
    expect(view.phase).toBe('error');
    expect(view.source).toBe('fixture');
    expect(view.message.length).toBeGreaterThan(0);
  });
});

describe('the task filter', () => {
  it('selects the task the reader picks', () => {
    const task = selectTask(MEASURED.tasks, 'tpch_q18_large_volume');
    expect(task?.task_id).toBe('tpch_q18_large_volume');
  });

  it('falls back to the first task when the pick is unknown', () => {
    const task = selectTask(MEASURED.tasks, 'not_a_task');
    expect(task?.task_id).toBe('tpch_q09_profit_measure');
  });

  it('holds no task when the page has none', () => {
    expect(selectTask([], 'tpch_q09_profit_measure')).toBeUndefined();
  });
});

describe('the three arms of a task', () => {
  it('are the one shot model, the agent with a loop, and the miners with a best of N', () => {
    const rows = armSummaries(MEASURED.tasks[0] as never);
    expect(rows.map((row) => row.arm)).toEqual([
      'one_shot_llm',
      'agent_loop',
      'miners_best_of_n',
    ]);
    expect(rows.map((row) => row.label)).toEqual([
      ARM_LABELS.one_shot_llm,
      ARM_LABELS.agent_loop,
      ARM_LABELS.miners_best_of_n,
    ]);
  });

  it('carry the measured numbers of the arm', () => {
    const rows = armSummaries(MEASURED.tasks[0] as never);
    expect(rows[0]?.pctEquivalent).toBe(41.7);
    expect(rows[0]?.medianReduction).toBe(12.4);
    expect(rows[0]?.p90Reduction).toBe(31);
    expect(rows[0]?.costUsd).toBe(0.41);
    expect(rows[2]?.pctEquivalent).toBe(91.7);
  });

  it('are empty for a task the run has not measured yet', () => {
    expect(armSummaries(MEASURED.tasks[1] as never)).toEqual([]);
  });
});

describe('the index DDL of a task', () => {
  it('holds the statements the measured run wrote', () => {
    expect(indexDdl(MEASURED.tasks[0] as never)).toBe(
      'create index concurrently lineitem_a on lineitem (l_shipdate)',
    );
  });

  it('is empty when the task carries no statement', () => {
    expect(indexDdl({ best: { indexes: [] } } as never)).toBe('');
  });

  it('tells whether a statement builds the index without locking the table', () => {
    expect(usesConcurrently('create index concurrently a on t (b)')).toBe(true);
    expect(usesConcurrently('create index a on t (b)')).toBe(false);
  });
});

describe('the index statements of a task', () => {
  it('drops the trailing semicolon of a statement', () => {
    const task = { best: { indexes: ['create index a on t (b);'] } } as never;
    expect(indexStatements(task)).toEqual(['create index a on t (b)']);
  });

  it('drops an empty statement', () => {
    const task = { best: { indexes: ['   ', 'create index a on t (b)'] } } as never;
    expect(indexStatements(task)).toEqual(['create index a on t (b)']);
  });

  it('keeps every statement of the task', () => {
    const task = {
      best: { indexes: ['create index concurrently a on t (b)', 'create index concurrently c on t (d)'] },
    } as never;
    expect(indexStatements(task)).toHaveLength(2);
  });
});

describe('an arm the contract does not hold', () => {
  it('keeps its own name', () => {
    const task = {
      arms: [
        {
          arm: 'a_new_arm',
          n: 1,
          pct_equivalent: 1,
          median_reduction: 1,
          p90_reduction: 1,
          cost_usd: 0,
        },
      ],
    } as never;
    expect(armSummaries(task)[0]?.label).toBe('a_new_arm');
  });
});

describe('the planner cost reduction', () => {
  it('is the share the optimised plan saves of the wasteful plan', () => {
    expect(plannerCostReduction(42000, 15000)).toBeCloseTo(64.2857, 3);
  });

  it('is unknown when the wasteful plan has no cost', () => {
    expect(plannerCostReduction(0, 0)).toBeNull();
  });
});
