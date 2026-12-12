// Astro configuration for the Tera FinOps portal (FRONTEND_SPEC.md section 2).
//
// The build reads only `docs/`, `benchmarks/results.json`, and `benchmarks/network.json` from the
// repository root, so nothing else in the root can enter the bundle.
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
      // CM-24 wires the repository `docs/` tree into this collection.
      editLink: {
        baseUrl: 'https://github.com/maziazi-labs/tera-subnet/edit/main/web/src/content/docs/docs/',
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
          label: 'Getting started',
          items: [{ label: 'Overview', slug: 'docs/getting-started/overview' }],
        },
        {
          label: 'Architecture',
          items: [{ label: 'Overview', slug: 'docs/architecture/overview' }],
        },
      ],
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
  },
});
