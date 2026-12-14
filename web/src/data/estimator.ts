/*
 * The illustrative FinOps calculator of the /benchmarks page (Dokumentasi.md section 13.4).
 *
 * The calculator is illustrative: the visitor changes three inputs and the page multiplies the
 * reduction of the Buffer I/O of the selected task. The result is always a range, and the range
 * always carries the disclaimer. The page never shows a single figure as a promise.
 */

/** The three inputs the visitor changes. */
export interface EstimatorInputs {
  /** How many times the workload runs in a day. */
  readonly runsPerDay: number;
  /** The share of the reads that miss the cache. */
  readonly cacheMissRatio: number;
  /** The price of one million I/O in US dollars. */
  readonly pricePerMillionIo: number;
}

/** The inputs the page starts with. */
export const DEFAULT_ESTIMATOR_INPUTS: EstimatorInputs = {
  runsPerDay: 10_000,
  cacheMissRatio: 0.1,
  pricePerMillionIo: 0.2,
};

/** The days of the month the calculator counts. */
export const DAYS_PER_MONTH = 30;

/** The sentence that always stands next to the range. */
export const ESTIMATOR_DISCLAIMER =
  'Estimate based on the stated inputs. Actual results depend on the production workload.';

/** The source of the default price. The price is an input with a source, not a claim. */
export const ESTIMATOR_PRICE_REFERENCE = {
  label: 'Amazon Aurora Standard, 0.20 US dollars per million I/O',
  url: 'https://aws.amazon.com/rds/aurora/pricing/',
} as const;

/** The two ends of the monthly range. */
export interface EstimatorRange {
  /** The low side of the range: half of the high side. */
  readonly lowMonthlyUsd: number;
  /** The high side of the range. */
  readonly highMonthlyUsd: number;
}

/**
 * Whether the calculator can say anything about the selected task. A task the measured run has
 * not written yet carries no Buffer I/O, so no estimate is shown for it.
 */
export function isMeasurable(anchorBuffers: number, bestBuffers: number): boolean {
  return anchorBuffers > 0 && bestBuffers >= 0;
}

/**
 * The monthly range of the estimate.
 *
 * `high = max(0, anchor buffers - best buffers) * cache miss ratio * runs per day * 30 days *
 * (price per million I/O / 1000000)`, and the low side is half of it.
 */
export function monthlySavingsRange(
  anchorBuffers: number,
  bestBuffers: number,
  inputs: EstimatorInputs = DEFAULT_ESTIMATOR_INPUTS,
): EstimatorRange {
  const savedBuffers = Math.max(0, anchorBuffers - bestBuffers);
  const highMonthlyUsd =
    savedBuffers *
    inputs.cacheMissRatio *
    inputs.runsPerDay *
    DAYS_PER_MONTH *
    (inputs.pricePerMillionIo / 1_000_000);
  return {
    lowMonthlyUsd: 0.5 * highMonthlyUsd,
    highMonthlyUsd,
  };
}

/** A price in US dollars with two decimals. */
export function formatUsd(value: number): string {
  return `$${value.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;
}

/** The range as the page writes it: the low side, the high side, and the unit. */
export function formatUsdRange(range: EstimatorRange): string {
  return `${formatUsd(range.lowMonthlyUsd)} - ${formatUsd(range.highMonthlyUsd)} / month`;
}
