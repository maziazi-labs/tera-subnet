import { useState } from 'react';
import {
  armSummaries,
  indexStatements,
  plannerCostReduction,
  selectTask,
  usesConcurrently,
} from '../data/benchmarks';
import type { BenchmarkTask } from '../data/contract';
import { formatReduction, NOT_MEASURED } from '../data/format';
import { formatUsd } from '../data/estimator';
import FinOpsCalculator from './FinOpsCalculator';

export interface TaskFilterProps {
  /** The tasks of the page. */
  readonly tasks: readonly BenchmarkTask[];
  /** The task the reader picked. */
  readonly selected: string;
  /** Called with the task the reader picks. */
  readonly onSelect: (taskId: string) => void;
}

/** The filter that picks the task the page shows. */
export function TaskFilter({ tasks, selected, onSelect }: TaskFilterProps) {
  return (
    <div className="flex flex-wrap items-center gap-3">
      <label className="text-sm font-semibold" htmlFor="benchmark-task">
        Task
      </label>
      <select
        id="benchmark-task"
        name="task"
        value={selected}
        onChange={(event) => onSelect(event.target.value)}
        className="min-h-11 rounded-control border border-border bg-surface px-3 py-2 font-mono text-sm"
      >
        {tasks.map((task) => (
          <option key={task.task_id} value={task.task_id}>
            {task.task_id}
          </option>
        ))}
      </select>
    </div>
  );
}

export interface ArmComparisonProps {
  /** The task the comparison is of. */
  readonly task: BenchmarkTask;
}

/**
 * The comparison of the three arms of the run: one shot language model, one agent with an
 * EXPLAIN loop, and the miners with a best of N specialists at an equal token budget.
 */
export function ArmComparison({ task }: ArmComparisonProps) {
  const rows = armSummaries(task);

  return (
    <section aria-label="The three arms of the run" className="mt-8">
      <h2 className="text-2xl font-semibold">The three arms at an equal budget</h2>
      <p className="mt-2 max-w-[68ch] text-ink-muted">
        Every arm answers the same task with the same token budget. The table holds the share of
        the answers that were equivalent, the reduction of the Buffer I/O, and what the arm cost.
      </p>

      {rows.length === 0 ? (
        <p className="mt-4 rounded-block border border-border bg-surface-secondary p-4">
          The measured run has written no arm for this task yet.
        </p>
      ) : (
        <div className="mt-4 overflow-x-auto">
          <table className="w-full border-collapse rounded-block border border-border text-left text-sm">
            <caption className="sr-only">The three arms of the run for {task.task_id}</caption>
            <thead className="bg-surface-secondary">
              <tr>
                <th scope="col" className="border-b border-border px-4 py-3">
                  Arm
                </th>
                <th scope="col" className="border-b border-border px-4 py-3">
                  Answers
                </th>
                <th scope="col" className="border-b border-border px-4 py-3">
                  Equivalent answers
                </th>
                <th scope="col" className="border-b border-border px-4 py-3">
                  Median reduction
                </th>
                <th scope="col" className="border-b border-border px-4 py-3">
                  p90 reduction
                </th>
                <th scope="col" className="border-b border-border px-4 py-3">
                  Cost
                </th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.arm}>
                  <th scope="row" className="border-b border-border px-4 py-3 font-medium">
                    {row.label}
                  </th>
                  <td className="border-b border-border px-4 py-3 font-mono">{row.n}</td>
                  <td className="border-b border-border px-4 py-3 font-mono">
                    {row.pctEquivalent.toFixed(1)} %
                  </td>
                  <td className="border-b border-border px-4 py-3 font-mono">
                    {row.medianReduction.toFixed(1)} %
                  </td>
                  <td className="border-b border-border px-4 py-3 font-mono">
                    {row.p90Reduction.toFixed(1)} %
                  </td>
                  <td className="border-b border-border px-4 py-3 font-mono">
                    {formatUsd(row.costUsd)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

export interface SqlRewritePanelProps {
  /** The task the panel is of. */
  readonly task: BenchmarkTask;
}

/**
 * The panel of the rewritten SQL. It shows the wasteful plan and the rewritten plan side by
 * side, the evidence that the rewrite was tested for equivalence, the index DDL the run
 * recommends, and the Buffer I/O and the planner cost of both plans.
 */
export function SqlRewritePanel({ task }: SqlRewritePanelProps) {
  const statements = indexStatements(task);
  const costReduction = plannerCostReduction(task.anchor.cost, task.best.cost);

  return (
    <section aria-label="The rewritten SQL and the index DDL" className="mt-12">
      <h2 className="text-2xl font-semibold">The rewrite and the index DDL</h2>
      <p className="mt-2 max-w-[68ch] text-ink-muted">
        The rewrite is only used when it returns the same rows as the wasteful plan. The index
        statement is written so the table stays writable while the index is built.
      </p>

      <div className="mt-4 grid gap-6 lg:grid-cols-2">
        <div>
          <h3 className="font-semibold text-diff-wasteful">Wasteful plan</h3>
          <pre className="mt-2 overflow-x-auto rounded-block border border-border bg-surface-secondary p-3 font-mono text-sm">
            <code>{task.anchor.sql}</code>
          </pre>
        </div>
        <div>
          <h3 className="font-semibold text-diff-optimised">Rewritten plan</h3>
          <pre className="mt-2 overflow-x-auto rounded-block border border-border bg-surface-secondary p-3 font-mono text-sm">
            <code>{task.best.sql}</code>
          </pre>
        </div>
      </div>

      <p className="mt-4 text-ink-muted">
        The rewrite was tested for equivalence on{' '}
        <span className="font-mono">{task.best.equivalent_on.param_sets}</span> parameter sets and{' '}
        <span className="font-mono">{task.best.equivalent_on.instances}</span> instances of the
        workload.
      </p>

      <div className="mt-6">
        <h3 className="font-semibold">The index DDL the run recommends</h3>
        {statements.length === 0 ? (
          <p className="mt-2 rounded-block border border-border bg-surface-secondary p-4">
            The measured run has written no index statement for this task yet.
          </p>
        ) : (
          statements.map((statement) => (
            <div key={statement} className="mt-2">
              <pre className="overflow-x-auto rounded-block border border-border bg-surface-secondary p-3 font-mono text-sm">
                <code>{statement}</code>
              </pre>
              <p className="mt-2 text-ink-muted">
                {usesConcurrently(statement)
                  ? 'The statement builds the index with CREATE INDEX CONCURRENTLY, so the table stays writable while the index is built.'
                  : 'The statement does not build the index concurrently. Add CREATE INDEX CONCURRENTLY before you run it on a table that takes writes.'}
              </p>
            </div>
          ))
        )}
      </div>

      <dl className="mt-6 grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
        <div>
          <dt className="text-sm text-ink-muted">Buffer I/O, wasteful plan</dt>
          <dd className="font-mono text-lg">{task.anchor.buffers}</dd>
        </div>
        <div>
          <dt className="text-sm text-ink-muted">Buffer I/O, rewritten plan</dt>
          <dd className="font-mono text-lg">{task.best.buffers}</dd>
        </div>
        <div>
          <dt className="text-sm text-ink-muted">Reduction of the Buffer I/O</dt>
          <dd className="font-mono text-lg">
            {formatReduction(task.anchor.buffers, task.best.buffers)}
          </dd>
        </div>
        <div>
          <dt className="text-sm text-ink-muted">Reduction of the planner cost</dt>
          <dd className="font-mono text-lg">
            {costReduction === null ? NOT_MEASURED : `${costReduction.toFixed(1)} %`}
          </dd>
        </div>
      </dl>
    </section>
  );
}

export interface BenchmarksExplorerProps {
  /** The tasks of the page. */
  readonly tasks: readonly BenchmarkTask[];
}

/**
 * The island of the /benchmarks page. The reader picks the task; the comparison of the three
 * arms, the panel of the rewritten SQL, and the calculator follow the pick.
 */
export default function BenchmarksExplorer({ tasks }: BenchmarksExplorerProps) {
  const [taskId, setTaskId] = useState<string>(tasks[0]?.task_id ?? '');
  const task = selectTask(tasks, taskId);

  if (!task) {
    return (
      <p className="mt-8 rounded-block border border-border bg-surface-secondary p-4">
        The measured run has written no task yet.
      </p>
    );
  }

  return (
    <div>
      <TaskFilter tasks={tasks} selected={task.task_id} onSelect={setTaskId} />
      <ArmComparison task={task} />
      <SqlRewritePanel task={task} />
      <FinOpsCalculator task={task} />
    </div>
  );
}
