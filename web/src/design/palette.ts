/*
 * The pairs of the visual system a reader can see. The contrast test and the contrast scan use
 * the same list, so the check that CI runs and the check that a developer runs locally cannot
 * drift apart.
 */
export interface ContrastPair {
  /** Name of the pair, used in the report. */
  readonly name: string;
  /** Name of the foreground token. */
  readonly foreground: string;
  /** Name of the background token. */
  readonly background: string;
}

export const CONTRAST_PAIRS: readonly ContrastPair[] = [
  { name: 'primary text on the surface', foreground: 'ink', background: 'surface' },
  { name: 'secondary text on the surface', foreground: 'ink-muted', background: 'surface' },
  { name: 'primary text on the secondary surface', foreground: 'ink', background: 'surface-secondary' },
  {
    name: 'secondary text on the secondary surface',
    foreground: 'ink-muted',
    background: 'surface-secondary',
  },
  { name: 'the accent on the surface', foreground: 'accent', background: 'surface' },
  { name: 'the accent on the secondary surface', foreground: 'accent', background: 'surface-secondary' },
  { name: 'the wasteful plan marker on the surface', foreground: 'diff-wasteful', background: 'surface' },
  {
    name: 'the optimised plan marker on the surface',
    foreground: 'diff-optimised',
    background: 'surface',
  },
];

/** The colour tokens every page needs. */
export const REQUIRED_TOKENS: readonly string[] = [
  'accent',
  'border',
  'diff-optimised',
  'diff-wasteful',
  'ink',
  'ink-muted',
  'surface',
  'surface-secondary',
];
