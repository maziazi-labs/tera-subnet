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

/**
 * Whether a route is the one the reader is on. The built pages carry the path of the route with a
 * trailing slash, so both paths are compared without it.
 */
export function isCurrentPath(pathname: string, href: string): boolean {
  const clean = (path: string): string => {
    const trimmed = path.replace(/\/+$/, '');
    return trimmed === '' ? '/' : trimmed;
  };
  return clean(pathname) === clean(href);
}
