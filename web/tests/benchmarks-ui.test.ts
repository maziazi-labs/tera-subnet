/*
 * The parts of the /benchmarks page that a reader sees: the comparison of the three arms, the
 * panel of the rewritten SQL with the index DDL, and the illustrative range calculator.
 */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import {
  ArmComparison,
  SqlRewritePanel,
  TaskFilter,
} from '../src/components/BenchmarksExplorer';
import { FinOpsCalculatorView } from '../src/components/FinOpsCalculator';
import type { BenchmarkTask } from '../src/data/contract';
import { ESTIMATOR_DISCLAIMER, DEFAULT_ESTIMATOR_INPUTS } from '../src/data/estimator';

const TASK: BenchmarkTask = {
  task_id: 'tpch_q09_profit_measure',
  anchor: {
    buffers: 12000,
    cost: 42000,
    sql: 'select sum(l_extendedprice) from lineitem',
  },
  best: {
    sql: 'select sum(l_extendedprice) from lineitem where l_shipdate = $1',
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
};

describe('the task filter', () => {
  it('names every task the page holds', () => {
    const markup = renderToStaticMarkup(
      createElement(TaskFilter, {
        tasks: [TASK],
        selected: TASK.task_id,
        onSelect: () => undefined,
      }),
    );
    expect(markup).toContain('tpch_q09_profit_measure');
    expect(markup).toContain('<select');
  });
});

describe('the comparison of the three arms', () => {
  it('shows the three arms with their measured numbers', () => {
    const markup = renderToStaticMarkup(createElement(ArmComparison, { task: TASK }));
    expect(markup).toContain('One shot language model');
    expect(markup).toContain('One agent with an EXPLAIN loop');
    expect(markup).toContain('Miners, best of N specialists');
    expect(markup).toContain('41.7 %');
    expect(markup).toContain('91.7 %');
    expect(markup).toContain('$7.12');
  });

  it('says that the run has measured no arm when the task holds none', () => {
    const markup = renderToStaticMarkup(
      createElement(ArmComparison, { task: { ...TASK, arms: [] } }),
    );
    expect(markup).toContain('The measured run has written no arm for this task yet.');
  });
});

describe('the panel of the rewritten SQL', () => {
  it('shows the wasteful plan and the rewritten plan side by side', () => {
    const markup = renderToStaticMarkup(createElement(SqlRewritePanel, { task: TASK }));
    expect(markup).toContain('Wasteful plan');
    expect(markup).toContain('Rewritten plan');
    expect(markup).toContain('select sum(l_extendedprice) from lineitem');
    expect(markup).toContain('select sum(l_extendedprice) from lineitem where l_shipdate = $1');
  });

  it('shows the evidence that the rewrite was tested for equivalence', () => {
    const markup = renderToStaticMarkup(createElement(SqlRewritePanel, { task: TASK }));
    expect(markup).toContain('4');
    expect(markup).toContain('12');
    expect(markup).toContain('parameter sets');
    expect(markup).toContain('instances');
  });

  it('shows the index DDL and the Buffer I/O of both plans', () => {
    const markup = renderToStaticMarkup(createElement(SqlRewritePanel, { task: TASK }));
    expect(markup).toContain('create index concurrently lineitem_a on lineitem (l_shipdate)');
    expect(markup).toContain('12000');
    expect(markup).toContain('6000');
    expect(markup).toContain('50.0 %');
  });
});

describe('the illustrative calculator', () => {
  it('shows the range and never a single figure', () => {
    const markup = renderToStaticMarkup(
      createElement(FinOpsCalculatorView, {
        anchorBuffers: TASK.anchor.buffers,
        bestBuffers: TASK.best.buffers,
        inputs: DEFAULT_ESTIMATOR_INPUTS,
      }),
    );
    // 6000 saved reads * 0.10 miss ratio * 10000 runs * 30 days * (0.20 / 1000000) = 36.00
    expect(markup).toContain('$18.00 - $36.00 / month');
  });

  it('carries the disclaimer of the estimate', () => {
    const markup = renderToStaticMarkup(
      createElement(FinOpsCalculatorView, {
        anchorBuffers: TASK.anchor.buffers,
        bestBuffers: TASK.best.buffers,
        inputs: DEFAULT_ESTIMATOR_INPUTS,
      }),
    );
    expect(markup).toContain(ESTIMATOR_DISCLAIMER);
  });

  it('says that the run has measured no Buffer I/O when the file holds none', () => {
    const markup = renderToStaticMarkup(
      createElement(FinOpsCalculatorView, {
        anchorBuffers: 0,
        bestBuffers: 0,
        inputs: DEFAULT_ESTIMATOR_INPUTS,
      }),
    );
    expect(markup).toContain('not measured yet');
    expect(markup).toContain(ESTIMATOR_DISCLAIMER);
  });
});
