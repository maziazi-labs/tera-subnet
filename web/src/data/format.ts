/*
 * The formatting of the measured numbers of the portal. The two data files carry the Buffer I/O
 * of a plan as one number (`Dokumentasi.md` section 5.7), so every label that shows it names the
 * plan it belongs to and never splits it into counters the file does not hold.
 */

/** The text shown for a value the measured run has not written yet. */
export const NOT_MEASURED = 'not measured yet';

/**
 * The share of the Buffer I/O the optimised plan saves of the wasteful plan, in percent. `null`
 * when the wasteful plan has no Buffer I/O to reduce, so no percentage is invented.
 */
export function bufferReduction(anchorBuffers: number, bestBuffers: number): number | null {
  if (anchorBuffers <= 0) {
    return null;
  }
  return (1 - bestBuffers / anchorBuffers) * 100;
}

/** The reduction for the page: a percentage, or the honest text of a value that is not measured. */
export function formatReduction(anchorBuffers: number, bestBuffers: number): string {
  const reduction = bufferReduction(anchorBuffers, bestBuffers);
  if (reduction === null) {
    return NOT_MEASURED;
  }
  return `${reduction.toFixed(1)} %`;
}
