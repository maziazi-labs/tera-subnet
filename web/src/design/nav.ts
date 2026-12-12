/*
 * The global navigation of the portal. FRONTEND_SPEC.md section 3: the navigation has exactly
 * these five routes. The link scan (`scripts/scan-links.ts`) checks that every one of them
 * resolves in the built site.
 */
export interface NavLink {
  /** Route path, always starting with a slash. */
  readonly href: string;
  /** Label shown in the navigation. */
  readonly label: string;
}

export const NAV_LINKS: readonly NavLink[] = [
  { href: '/', label: 'Home' },
  { href: '/benchmarks', label: 'Benchmarks' },
  { href: '/docs', label: 'Docs' },
  { href: '/whitepaper', label: 'Whitepaper' },
  { href: '/network', label: 'Network' },
];

/** The file the route is built to, relative to the build output directory. */
export function outputPathFor(href: string): string {
  const clean = href.replace(/^\//, '').replace(/\/$/, '');
  return clean === '' ? 'index.html' : `${clean}/index.html`;
}
