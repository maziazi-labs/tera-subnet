import { describe, expect, it } from 'vitest';
import { AA_LARGE_TEXT, AA_NORMAL_TEXT, contrastRatio } from '../src/design/contrast';
import { CONTRAST_PAIRS, REQUIRED_TOKENS } from '../src/design/palette';
import { readColorTokens } from '../src/design/tokens';

const tokens = readColorTokens();

describe('the tokens of the visual system', () => {
  it('holds every colour of the specification', () => {
    expect(Object.keys(tokens).sort()).toEqual([...REQUIRED_TOKENS].sort());
  });
});

describe('the contrast of the visual system', () => {
  for (const pair of CONTRAST_PAIRS) {
    it(`keeps ${pair.name} at WCAG AA`, () => {
      const foreground = tokens[pair.foreground];
      const background = tokens[pair.background];
      expect(foreground).toBeDefined();
      expect(background).toBeDefined();
      const ratio = contrastRatio(foreground as string, background as string);
      expect(ratio).toBeGreaterThanOrEqual(AA_NORMAL_TEXT);
    });
  }

  it('keeps the white text of a button on the accent at WCAG AA', () => {
    const accent = tokens['accent'];
    expect(accent).toBeDefined();
    expect(contrastRatio('#ffffff', accent as string)).toBeGreaterThanOrEqual(AA_NORMAL_TEXT);
  });

  it('keeps the accent readable on the secondary surface for large text', () => {
    const accent = tokens['accent'];
    const background = tokens['surface-secondary'];
    expect(accent).toBeDefined();
    expect(background).toBeDefined();
    expect(contrastRatio(accent as string, background as string)).toBeGreaterThanOrEqual(AA_LARGE_TEXT);
  });
});
