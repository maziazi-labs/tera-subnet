import { useState } from 'react';
import type { BenchmarkTask } from '../data/contract';
import {
  DEFAULT_ESTIMATOR_INPUTS,
  ESTIMATOR_DISCLAIMER,
  ESTIMATOR_PRICE_REFERENCE,
  formatUsdRange,
  isMeasurable,
  monthlySavingsRange,
  type EstimatorInputs,
} from '../data/estimator';
import { NOT_MEASURED } from '../data/format';

export interface FinOpsCalculatorViewProps {
  /** The Buffer I/O of the wasteful plan of the selected task. */
  readonly anchorBuffers: number;
  /** The Buffer I/O of the optimised plan of the selected task. */
  readonly bestBuffers: number;
  /** The inputs the reader set. */
  readonly inputs: EstimatorInputs;
}

/**
 * The calculator of one task in one state. The state is a parameter, so the range and the
 * disclaimer can be drawn without a browser.
 */
export function FinOpsCalculatorView({
  anchorBuffers,
  bestBuffers,
  inputs,
}: FinOpsCalculatorViewProps) {
  const measurable = isMeasurable(anchorBuffers, bestBuffers);
  const range = monthlySavingsRange(anchorBuffers, bestBuffers, inputs);

  return (
    <section
      aria-label="The illustrative FinOps calculator"
      className="rounded-block border border-border bg-surface-secondary p-5"
    >
      <h3 className="text-lg font-semibold">What the saving is worth</h3>
      <p className="mt-2 text-sm text-ink-muted">
        The calculator multiplies the Buffer I/O the optimised plan saves in the selected task by
        the three inputs below. The result is a range, because the share of the reads that reach
        the disk and the price of a read differ from one production database to the next.
      </p>

      <dl className="mt-4 grid gap-4 sm:grid-cols-3">
        <div>
          <dt className="text-sm text-ink-muted">Saved reads per run</dt>
          <dd className="font-mono text-lg" data-testid="estimator-saved-reads">
            {measurable ? Math.max(0, anchorBuffers - bestBuffers) : NOT_MEASURED}
          </dd>
        </div>
        <div>
          <dt className="text-sm text-ink-muted">Monthly range</dt>
          <dd className="font-mono text-lg" data-testid="estimator-range">
            {measurable ? formatUsdRange(range) : NOT_MEASURED}
          </dd>
        </div>
        <div>
          <dt className="text-sm text-ink-muted">Runs per day</dt>
          <dd className="font-mono text-lg" data-testid="estimator-runs">
            {inputs.runsPerDay.toLocaleString('en-US')}
          </dd>
        </div>
      </dl>

      <p className="mt-4 max-w-[68ch] text-sm text-ink-muted" data-testid="estimator-disclaimer">
        {ESTIMATOR_DISCLAIMER}
      </p>
    </section>
  );
}

export interface FinOpsCalculatorProps {
  /** The task the calculator reads. */
  readonly task: BenchmarkTask;
}

function numberOrPrevious(value: string, previous: number, max = Number.POSITIVE_INFINITY): number {
  const parsed = Number.parseFloat(value);
  if (!Number.isFinite(parsed) || parsed < 0) {
    return previous;
  }
  return Math.min(parsed, max);
}

/**
 * The island of the calculator. The visitor changes the three inputs and the range follows. The
 * low side of the range is half of the high side, and the disclaimer stands next to the range.
 */
export default function FinOpsCalculator({ task }: FinOpsCalculatorProps) {
  const [inputs, setInputs] = useState<EstimatorInputs>(DEFAULT_ESTIMATOR_INPUTS);

  return (
    <div className="mt-8 grid gap-6 lg:grid-cols-[2fr_1fr]">
      <FinOpsCalculatorView
        anchorBuffers={task.anchor.buffers}
        bestBuffers={task.best.buffers}
        inputs={inputs}
      />

      <form
        aria-label="The inputs of the calculator"
        className="rounded-block border border-border p-5"
        onSubmit={(event) => event.preventDefault()}
      >
        <h3 className="text-sm font-semibold">The inputs</h3>

        <div className="mt-4">
          <label className="block text-sm" htmlFor="estimator-runs-per-day">
            Runs per day
          </label>
          <input
            id="estimator-runs-per-day"
            name="runsPerDay"
            type="number"
            min={0}
            step={1}
            value={inputs.runsPerDay}
            onChange={(event) =>
              setInputs({
                ...inputs,
                runsPerDay: numberOrPrevious(event.target.value, inputs.runsPerDay),
              })
            }
            className="mt-1 min-h-11 w-full rounded-control border border-border bg-surface px-3 py-2 font-mono"
          />
        </div>

        <div className="mt-4">
          <label className="block text-sm" htmlFor="estimator-cache-miss-ratio">
            Cache miss ratio
          </label>
          <input
            id="estimator-cache-miss-ratio"
            name="cacheMissRatio"
            type="number"
            min={0}
            max={1}
            step={0.01}
            value={inputs.cacheMissRatio}
            onChange={(event) =>
              setInputs({
                ...inputs,
                cacheMissRatio: numberOrPrevious(event.target.value, inputs.cacheMissRatio, 1),
              })
            }
            className="mt-1 min-h-11 w-full rounded-control border border-border bg-surface px-3 py-2 font-mono"
          />
        </div>

        <div className="mt-4">
          <label className="block text-sm" htmlFor="estimator-price-per-million">
            Price per million I/O (US dollars)
          </label>
          <input
            id="estimator-price-per-million"
            name="pricePerMillionIo"
            type="number"
            min={0}
            step={0.01}
            value={inputs.pricePerMillionIo}
            onChange={(event) =>
              setInputs({
                ...inputs,
                pricePerMillionIo: numberOrPrevious(
                  event.target.value,
                  inputs.pricePerMillionIo,
                ),
              })
            }
            className="mt-1 min-h-11 w-full rounded-control border border-border bg-surface px-3 py-2 font-mono"
          />
          <p className="mt-2 text-sm text-ink-muted">
            The default price is a reference, not a claim:{' '}
            <a href={ESTIMATOR_PRICE_REFERENCE.url} className="text-accent underline">
              {ESTIMATOR_PRICE_REFERENCE.label}
            </a>
            .
          </p>
        </div>
      </form>
    </div>
  );
}
