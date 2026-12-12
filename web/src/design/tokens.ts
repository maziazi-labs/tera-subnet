/*
 * Reader for the design tokens. The colours live in `src/styles/tokens.css` and nowhere else, so
 * the contrast test and the components cannot drift apart.
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const TOKENS_FILE = fileURLToPath(new URL('../styles/tokens.css', import.meta.url));

const COLOR_TOKEN = /--color-([a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{3,8})\s*;/g;

/** The colour tokens of the visual system, keyed by name without the `--color-` prefix. */
export function parseColorTokens(css: string): Record<string, string> {
  const tokens: Record<string, string> = {};
  for (const match of css.matchAll(COLOR_TOKEN)) {
    const name = match[1];
    const value = match[2];
    if (name !== undefined && value !== undefined) {
      tokens[name] = value;
    }
  }
  return tokens;
}

/** The colour tokens read from the token file on disk. */
export function readColorTokens(path: string = TOKENS_FILE): Record<string, string> {
  return parseColorTokens(readFileSync(path, 'utf8'));
}
