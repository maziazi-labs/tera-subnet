// Astro configuration for the Tera FinOps portal (FRONTEND_SPEC.md section 2).
//
// The build reads only the docs collection, `benchmarks/results.json`, and `benchmarks/network.json`
// from the repository root, so nothing else in the root can enter the bundle.
import { defineConfig } from 'astro/config';
import react from '@astrojs/react';
import starlight from '@astrojs/starlight';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  integrations: [
    react(),
    starlight({
      title: 'Tera FinOps',
      description:
        'Tera FinOps: a Bittensor subnet that finds PostgreSQL cost savings and submits them as pull requests.',
      // The docs of the repository are the single source of truth and stay readable on GitHub.
      // CM-24 wires the repository `docs/` tree into this collection. The collection reads the
      // files from outside the folder of the site, so the path of the file is relative to it and
      // the link of the base ends with the folder of the site.
      editLink: {
        baseUrl: 'https://github.com/maziazi-labs/tera-subnet/edit/main/web/',
      },
      // Every docs page carries the link to its source on GitHub.
      components: {
        EditLink: './src/components/EditLink.astro',
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/maziazi-labs/tera-subnet',
        },
      ],
      customCss: ['./src/styles/starlight.css'],
      sidebar: [
        {
          // The five routes of the portal, so that a reader of the docs reaches the other pages.
          label: 'Portal',
          items: [
            { label: 'Home', link: '/' },
            { label: 'Benchmarks', link: '/benchmarks' },
            { label: 'Docs', link: '/docs' },
            { label: 'Whitepaper', link: '/whitepaper' },
            { label: 'Network', link: '/network' },
          ],
        },
        {
          label: 'Getting started',
          items: [{ label: 'The command line', slug: 'docs/getting-started/cli' }],
        },
        {
          label: 'Architecture',
          items: [{ label: 'Overview', slug: 'docs/architecture/overview' }],
        },
        {
          label: 'Operators',
          items: [{ label: 'The runbooks', slug: 'docs/operators/index' }],
        },
        {
          label: 'Incentive mechanism',
          items: [
            { label: 'Overview', slug: 'docs/incentive-mechanism/README' },
            { label: 'The raw score', slug: 'docs/incentive-mechanism/scoring' },
            { label: 'The deduplication', slug: 'docs/incentive-mechanism/dedup' },
            { label: 'The tiers and the champion', slug: 'docs/incentive-mechanism/tiers-and-champion' },
          ],
        },
        {
          label: 'Whitepaper',
          items: [{ label: 'The source', slug: 'docs/whitepaper/index' }],
        },
        {
          label: 'Reference',
          items: [
            { label: 'The command line', slug: 'docs/reference/cli' },
            { label: 'The findings', slug: 'docs/FINDINGS' },
          ],
        },
      ],
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
  },
});
