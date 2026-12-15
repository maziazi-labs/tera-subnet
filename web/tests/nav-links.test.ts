import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { NAV_LINKS, isCurrentPath, outputPathFor } from '../src/design/nav';

const WEB_ROOT = fileURLToPath(new URL('..', import.meta.url));

describe('the global navigation', () => {
  it('has exactly the five routes of the specification', () => {
    expect(NAV_LINKS.map((link) => link.href)).toEqual([
      '/',
      '/benchmarks',
      '/docs',
      '/whitepaper',
      '/network',
    ]);
  });

  it('has a source page for every route', () => {
    const sources: Record<string, string> = {
      '/': 'src/pages/index.astro',
      '/benchmarks': 'src/pages/benchmarks.astro',
      // The documentation lives in the root `docs/` tree, which the collection reads (CM-24).
      '/docs': '../docs/index.md',
      '/whitepaper': 'src/pages/whitepaper.astro',
      '/network': 'src/pages/network.astro',
    };
    for (const link of NAV_LINKS) {
      const source = sources[link.href];
      expect(source).toBeDefined();
      expect(existsSync(join(WEB_ROOT, source as string))).toBe(true);
    }
  });

  it('names the file every route is built to', () => {
    expect(outputPathFor('/')).toBe('index.html');
    expect(outputPathFor('/benchmarks')).toBe('benchmarks/index.html');
    expect(outputPathFor('/network')).toBe('network/index.html');
  });

  it('marks the route the reader is on, with or without a trailing slash', () => {
    expect(isCurrentPath('/', '/')).toBe(true);
    expect(isCurrentPath('/benchmarks/', '/benchmarks')).toBe(true);
    expect(isCurrentPath('/benchmarks', '/benchmarks')).toBe(true);
    expect(isCurrentPath('/benchmarks/', '/')).toBe(false);
    expect(isCurrentPath('/', '/benchmarks')).toBe(false);
  });
});
