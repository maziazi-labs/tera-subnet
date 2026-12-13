/*
 * The writing rules of `CONTRIBUTING.md` ("Writing") over the public text of the repository: the
 * `docs/` tree and the `web/` tree. The same rule is a test of the web package
 * (`tests/text-scan.test.ts`); this script is the one a contributor runs by hand.
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { scanText } from '../src/design/text-rules.ts';

const SKIP_DIRS = new Set(['node_modules', 'dist', '.astro', '.wrangler', 'coverage', '.git']);
const WEB_ROOT = resolve(process.cwd());
const ROOTS = [resolve(WEB_ROOT, '..', 'docs'), WEB_ROOT];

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

const violations = ROOTS.flatMap((root) =>
  filesIn(root).flatMap((file) => {
    if (statSync(file).size > 2_000_000) {
      return [];
    }
    return scanText(readFileSync(file, 'utf8'), relative(resolve(WEB_ROOT, '..'), file));
  }),
);

if (violations.length > 0) {
  for (const violation of violations) {
    console.error(`${violation.file}:${violation.line}: ${violation.rule} (${violation.match})`);
  }
  console.error(`scan-text: ${violations.length} violation(s)`);
  process.exit(1);
}

console.log('scan-text: no em dash and no banned phrase in docs/ and web/');
