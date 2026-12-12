/*
 * The five navigation links of the portal, checked against the built site. Every route of the
 * navigation must exist in the build output, and the navigation of the home page must link to
 * each of them.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { NAV_LINKS, outputPathFor } from '../src/design/nav.ts';

const DIST = resolve(process.cwd(), 'dist');

if (!existsSync(DIST)) {
  console.error('scan-links: there is no build output, run the build first');
  process.exit(1);
}

const home = join(DIST, 'index.html');
const homeHtml = existsSync(home) ? readFileSync(home, 'utf8') : '';

let failed = false;

for (const link of NAV_LINKS) {
  const target = join(DIST, outputPathFor(link.href));
  const built = existsSync(target);
  const linked = homeHtml.includes(`href="${link.href}"`);
  if (!built || !linked) {
    failed = true;
    console.error(
      `scan-links: ${link.href} ${built ? 'is built but not linked' : 'is not built'}`,
    );
  } else {
    console.log(`scan-links: ${link.href} resolves to ${outputPathFor(link.href)}`);
  }
}

if (failed) {
  console.error('scan-links: the navigation does not resolve');
  process.exit(1);
}

console.log(`scan-links: the ${NAV_LINKS.length} navigation links resolve`);
