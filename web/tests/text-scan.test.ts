import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { scanText } from '../src/design/text-rules';

const WEB_ROOT = fileURLToPath(new URL('..', import.meta.url));
const SKIP_DIRS = new Set(['node_modules', 'dist', '.astro', '.wrangler', 'coverage', '.git']);

function filesIn(directory: string): string[] {
  const found: string[] = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) {
        continue;
      }
      found.push(...filesIn(join(directory, entry.name)));
      continue;
    }
    if (entry.isFile()) {
      found.push(join(directory, entry.name));
    }
  }
  return found;
}

describe('the writing rules of the portal', () => {
  it('holds no em dash and no banned phrase under web/', () => {
    const violations = filesIn(WEB_ROOT).flatMap((file) => {
      if (statSync(file).size > 2_000_000) {
        return [];
      }
      return scanText(readFileSync(file, 'utf8'), relative(WEB_ROOT, file));
    });
    expect(violations).toEqual([]);
  });
});
