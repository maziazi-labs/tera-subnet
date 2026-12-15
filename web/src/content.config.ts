import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { docsSchema } from '@astrojs/starlight/schema';

/*
 * The documentation of the repository is the single source of truth and lives in the root
 * `docs/` tree. The collection reads it from there, so the pages of the portal and the files of
 * the repository are the same files (CM-24).
 *
 * The pattern names the public pages of the tree. The execution logs of the repository
 * (`EXECUTION.md`, `TIMELINE.md`, `SCALING_HOSTING.md`, and `README.md`) stay on GitHub and are
 * not part of the navigation of the portal.
 */
export const collections = {
  docs: defineCollection({
    loader: glob({
      base: '../docs',
      pattern: [
        'index.md',
        'FINDINGS.md',
        'getting-started/**/*.md',
        'architecture/**/*.md',
        'operators/**/*.md',
        'whitepaper/**/*.md',
        'incentive-mechanism/**/*.md',
        'reference/**/*.md',
      ],
      // The collection of the docs lives outside the folder of the site, so the id carries the
      // prefix of the collection. The routes of the portal stay `/docs/...` and the sidebar of
      // the configuration names the slugs with the same prefix.
      generateId: ({ entry }) => `docs/${entry.replace(/\.md$/, '')}`,
    }),
    schema: docsSchema(),
  }),
};
