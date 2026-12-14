/*
 * The view of the benchmark results that the /benchmarks page draws: the three states of the
 * page, the task filter, the three arms of a task, the index DDL, and the planner cost.
 *
 * The rules of the writing live in `Dokumentasi.md` section 13.3 and 13.4. Every number of the
 * page comes from the measured file; a value the run has not written is never invented.
 */
import type {
  BenchmarkArmName,
  BenchmarkResults,
  BenchmarkTask,
} from './contract';
import { fixtureBenchmarkResults } from './fixtures';
import type { DataSource, LoadState } from './load';

/** The three states of the page (FRONTEND_SPEC.md section 5). */
export type BenchmarksPhase = 'loaded' | 'empty' | 'error';

/** What the page draws for one state. */
export interface BenchmarksView {
  /** The state of the page. */
  readonly phase: BenchmarksPhase;
  /** Whether the tasks come from the measured run or from the scaffold fixture. */
  readonly source: DataSource;
  /** The tasks of the page. */
  readonly tasks: readonly BenchmarkTask[];
  /** The sentence that names the state. */
  readonly message: string;
}

/** The label of every arm of the comparison. */
export const ARM_LABELS: Record<BenchmarkArmName, string> = {
  one_shot_llm: 'One shot language model',
  agent_loop: 'One agent with an EXPLAIN loop',
  miners_best_of_n: 'Miners, best of N specialists',
};

/** One row of the comparison of the three arms. */
export interface ArmSummary {
  /** The arm of the run. */
  readonly arm: BenchmarkArmName;
  /** The name the reader sees. */
  readonly label: string;
  /** How many answers the arm produced. */
  readonly n: number;
  /** The share of the answers that were equivalent, in percent. */
  readonly pctEquivalent: number;
  /** The median reduction of the Buffer I/O, in percent. */
  readonly medianReduction: number;
  /** The p90 reduction of the Buffer I/O, in percent. */
  readonly p90Reduction: number;
  /** What the arm cost, in US dollars. */
  readonly costUsd: number;
}

/**
 * The view of the page for one state of the measured file. The page falls back to the scaffold
 * fixture when the run has not written the file, so the structure of the page stays readable.
 */
export function benchmarksView(raw: LoadState<BenchmarkResults>): BenchmarksView {
  if (raw.status === 'error') {
    return {
      phase: 'error',
      source: 'fixture',
      tasks: fixtureBenchmarkResults.tasks,
      message: raw.message,
    };
  }
  if (raw.status === 'empty') {
    return {
      phase: 'empty',
      source: 'fixture',
      tasks: fixtureBenchmarkResults.tasks,
      message: raw.message,
    };
  }
  if (raw.data.tasks.length === 0) {
    return {
      phase: 'empty',
      source: raw.source,
      tasks: [],
      message: 'The measured run has written no task yet.',
    };
  }
  return {
    phase: 'loaded',
    source: raw.source,
    tasks: raw.data.tasks,
    message: '',
  };
}

/** The task the reader picks, or the first task when the pick is unknown. */
export function selectTask(
  tasks: readonly BenchmarkTask[],
  taskId: string | undefined,
): BenchmarkTask | undefined {
  if (tasks.length === 0) {
    return undefined;
  }
  return tasks.find((task) => task.task_id === taskId) ?? tasks[0];
}

/** The three arms of one task, in the order of the run. */
export function armSummaries(task: BenchmarkTask): ArmSummary[] {
  return task.arms.map((arm) => ({
    arm: arm.arm,
    // A run that names an arm the contract does not hold still shows its own name.
    label: ARM_LABELS[arm.arm] ?? arm.arm,
    n: arm.n,
    pctEquivalent: arm.pct_equivalent,
    medianReduction: arm.median_reduction,
    p90Reduction: arm.p90_reduction,
    costUsd: arm.cost_usd,
  }));
}

/**
 * The index statements the run wrote for one task. Every statement is trimmed and loses its
 * trailing semicolon, so the page never shows a statement twice separated by two semicolons.
 */
export function indexStatements(task: BenchmarkTask): string[] {
  return task.best.indexes
    .map((statement) => statement.trim().replace(/;\s*$/, ''))
    .filter((statement) => statement.length > 0);
}

/** The index statements of one task as one text. */
export function indexDdl(task: BenchmarkTask): string {
  return indexStatements(task).join(';\n');
}

/**
 * Whether a statement builds the index without locking the table for the write. The page never
 * rewrites a statement of the measured run; it only says what the statement does.
 */
export function usesConcurrently(ddl: string): boolean {
  return /\bconcurrently\b/i.test(ddl);
}

/**
 * The share of the planner cost the optimised plan saves of the wasteful plan, in percent.
 * `null` when the wasteful plan has no cost, so no percentage is invented.
 */
export function plannerCostReduction(anchorCost: number, bestCost: number): number | null {
  if (anchorCost <= 0) {
    return null;
  }
  return (1 - bestCost / anchorCost) * 100;
}
