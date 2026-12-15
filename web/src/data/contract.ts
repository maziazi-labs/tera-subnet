/*
 * The data contracts of the portal. The two files are the only inputs the build reads from the
 * repository root (`benchmarks/results.json` and `benchmarks/network.json`); the shapes are the
 * ones of `Dokumentasi.md` section 5.7 and the ones of `docs/reference/results.schema.json`.
 */

export type BenchmarkArmName = 'one_shot_llm' | 'agent_loop' | 'miners_best_of_n';

export type BenchmarkArch = 'x86_64' | 'arm64';

export interface BenchmarkArm {
  readonly arm: BenchmarkArmName;
  readonly n: number;
  readonly model: string;
  readonly pct_equivalent: number;
  readonly median_reduction: number;
  readonly p90_reduction: number;
  readonly median_reduction_ci: readonly [number, number];
  readonly cost_usd: number;
  readonly tokens: number;
}

export interface BenchmarkAnchor {
  readonly buffers: number;
  readonly cost: number;
  readonly sql: string;
}

export interface BenchmarkBest {
  readonly sql: string;
  readonly indexes: readonly string[];
  readonly buffers: number;
  readonly cost: number;
  readonly equivalent_on: {
    readonly param_sets: number;
    readonly instances: number;
  };
}

export interface BenchmarkTask {
  readonly task_id: string;
  readonly anchor: BenchmarkAnchor;
  readonly best: BenchmarkBest;
  readonly arms: readonly BenchmarkArm[];
}

/** The arm of the run, over every task of the run. */
export interface BenchmarkArmSummary {
  readonly arm: BenchmarkArmName;
  readonly n: number;
  readonly model: string;
  readonly pct_equivalent: number;
  readonly median_reduction: number;
  readonly p90_reduction: number;
  readonly median_reduction_ci: readonly [number, number];
  readonly cost_usd: number;
  readonly tokens: number;
}

/** The verdict of the decision rule of `Dokumentasi.md` section 13.3. */
export interface BenchmarkDecision {
  readonly rule: string;
  readonly first_arm: BenchmarkArmName;
  readonly second_arm: BenchmarkArmName;
  readonly approximately_equal: boolean;
  readonly median_gap_points: number;
  readonly ci_overlap: boolean;
}

/** The summary of the run, over every task of the run. */
export interface BenchmarkSummary {
  readonly arms: readonly BenchmarkArmSummary[];
  readonly decision: BenchmarkDecision;
}

export interface BenchmarkResults {
  readonly schema_version: string;
  readonly generated_at: string;
  readonly provider: string;
  readonly model: string;
  readonly image_digest: string;
  readonly arch: BenchmarkArch;
  readonly postgres_version: string;
  readonly tasks: readonly BenchmarkTask[];
  readonly summary: BenchmarkSummary;
}

export interface NetworkHyperparameters {
  readonly commit_reveal_weights_enabled: boolean;
  readonly tempo: number;
  readonly max_allowed_uids: number;
  readonly yuma: string;
}

export interface NetworkSnapshot {
  readonly schema_version: string;
  readonly network: 'test';
  readonly netuid: number;
  readonly taostats_url: string;
  readonly snapshot_block: number;
  readonly snapshot_at: string;
  readonly hyperparameters: NetworkHyperparameters;
  readonly ghcr_image: string;
  readonly release_tag: string;
  readonly neurons_count: number;
}
