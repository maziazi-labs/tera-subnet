/*
 * The illustrative FinOps calculator of the /benchmarks page (Dokumentasi.md section 13.4).
 * The page shows a range, never a single figure, and the range carries the disclaimer.
 */
import { describe, expect, it } from 'vitest';
import {
  DAYS_PER_MONTH,
  DEFAULT_ESTIMATOR_INPUTS,
  ESTIMATOR_DISCLAIMER,
  formatUsd,
  formatUsdRange,
  isMeasurable,
  monthlySavingsRange,
  type EstimatorInputs,
} from '../src/data/estimator';

const INPUTS: EstimatorInputs = {
  runsPerDay: 10_000,
  cacheMissRatio: 0.1,
  pricePerMillionIo: 0.2,
};

describe('the default inputs of the calculator', () => {
  it('are the inputs the issue names', () => {
    expect(DEFAULT_ESTIMATOR_INPUTS).toEqual({
      runsPerDay: 10_000,
      cacheMissRatio: 0.1,
      pricePerMillionIo: 0.2,
    });
  });

  it('count thirty days in a month', () => {
    expect(DAYS_PER_MONTH).toBe(30);
  });
});

describe('the monthly range of the calculator', () => {
  it('follows the formula of the issue', () => {
    // 400 saved reads * 0.10 miss ratio * 10000 runs * 30 days * (0.20 / 1000000) = 2.40
    const range = monthlySavingsRange(1000, 600, INPUTS);
    expect(range.highMonthlyUsd).toBeCloseTo(2.4, 10);
  });

  it('puts half of the high side on the low side', () => {
    const range = monthlySavingsRange(1000, 600, INPUTS);
    expect(range.lowMonthlyUsd).toBeCloseTo(0.5 * range.highMonthlyUsd, 10);
  });

  it('is zero when the optimised plan reads more than the wasteful plan', () => {
    const range = monthlySavingsRange(600, 1000, INPUTS);
    expect(range.highMonthlyUsd).toBe(0);
    expect(range.lowMonthlyUsd).toBe(0);
  });

  it('follows the inputs the reader changes', () => {
    const doubled = monthlySavingsRange(1000, 600, { ...INPUTS, runsPerDay: 20_000 });
    expect(doubled.highMonthlyUsd).toBeCloseTo(2 * monthlySavingsRange(1000, 600, INPUTS).highMonthlyUsd, 10);
  });

  it('is a range and never a single figure', () => {
    const range = monthlySavingsRange(1000, 600, INPUTS);
    expect(range.lowMonthlyUsd).toBeLessThan(range.highMonthlyUsd);
  });
});

describe('the measurability of the calculator', () => {
  it('is measurable when the wasteful plan reads something', () => {
    expect(isMeasurable(1000, 600)).toBe(true);
  });

  it('is not measurable when the run has written no Buffer I/O', () => {
    expect(isMeasurable(0, 0)).toBe(false);
  });
});

describe('the money of the calculator', () => {
  it('writes US dollars with two decimals', () => {
    expect(formatUsd(1.2)).toBe('$1.20');
    expect(formatUsd(0)).toBe('$0.00');
    expect(formatUsd(1234.5)).toBe('$1,234.50');
  });

  it('writes the range and the unit of the range', () => {
    const range = monthlySavingsRange(1000, 600, INPUTS);
    expect(formatUsdRange(range)).toBe('$1.20 - $2.40 / month');
  });
});

describe('the disclaimer of the range', () => {
  it('is the sentence the issue names', () => {
    expect(ESTIMATOR_DISCLAIMER).toBe(
      'Estimate based on the stated inputs. Actual results depend on the production workload.',
    );
  });
});
