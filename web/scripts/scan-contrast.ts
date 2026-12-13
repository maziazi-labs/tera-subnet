/*
 * The contrast of the visual system, computed from the token file (FRONTEND_SPEC.md section 8).
 * The same rule is a test of the web package (`tests/contrast.test.ts`); this script prints the
 * ratios and is the one a contributor runs by hand.
 */
import { AA_NORMAL_TEXT, contrastRatio } from '../src/design/contrast.ts';
import { CONTRAST_PAIRS } from '../src/design/palette.ts';
import { readColorTokens } from '../src/design/tokens.ts';

const tokens = readColorTokens();
let failed = false;

for (const pair of CONTRAST_PAIRS) {
  const foreground = tokens[pair.foreground];
  const background = tokens[pair.background];
  if (foreground === undefined || background === undefined) {
    console.error(`scan-contrast: the token ${pair.foreground} or ${pair.background} is missing`);
    failed = true;
    continue;
  }
  const ratio = contrastRatio(foreground, background);
  const verdict = ratio >= AA_NORMAL_TEXT ? 'ok' : 'below WCAG AA';
  console.log(
    `${pair.name}: ${ratio.toFixed(2)}:1 (${foreground} on ${background}) ${verdict}`,
  );
  if (ratio < AA_NORMAL_TEXT) {
    failed = true;
  }
}

if (failed) {
  console.error('scan-contrast: the contrast of the visual system is below WCAG AA');
  process.exit(1);
}

console.log('scan-contrast: every pair of the visual system is at WCAG AA');
