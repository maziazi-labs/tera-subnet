/*
 * The data contracts of the portal. The two files are the only inputs the build reads from the
 * repository root (`benchmarks/results.json` and `benchmarks/network.json`); the shapes are the
 * ones of `Dokumentasi.md` section 5.7.
 */

export type BenchmarkArmName = 'one_shot_llm' | 'agent_loop' | 'miners_best_of_n';

export interface BenchmarkArm {
  readonly arm: BenchmarkArmName;
  readonly n: number;
  readonly pct_equivalent: number;
  readonly median_reduction: number;
  readonly p90_reduction: number;
  readonly cost_usd: number;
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

export interface BenchmarkResults {
  readonly schema_version: string;
  readonly generated_at: string;
  readonly image_digest: string;
  readonly arch: string;
  readonly postgres_version: string;
  readonly tasks: readonly BenchmarkTask[];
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
