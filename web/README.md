# web

The public portal: Astro with Starlight, React islands, Tailwind, TypeScript
(`FRONTEND_SPEC.md`, a local planning file that is not tracked).

- Routes: `/`, `/benchmarks`, `/whitepaper`, `/network`, and the docs pages generated from
  `src/content/docs/docs/`.
- The build reads only the docs collection, `benchmarks/results.json`, and
  `benchmarks/network.json`.
- Text rules of `CONTRIBUTING.md` ("Writing") are scanned in CI.

CM-25 adds the scaffold and the first deploy; CM-26 and CM-27 add the two data routes. The pipeline
job `web` starts running when `package.json` exists.

## The commands

```bash
cd web
npm ci
npm run check          # astro check and the tests of the package
npm run build          # the static site in web/dist
npm run scan:text      # the writing rules over docs/ and web/
npm run scan:contrast  # the contrast of the visual system, computed from the token file
npm run scan:links     # the five navigation links against the build output
```

## The layout

| Path | Content |
| --- | --- |
| `astro.config.ts` | Astro, Starlight for `/docs`, React for the islands, Tailwind through the Vite plugin |
| `src/styles/tokens.css` | the design tokens, the single source of truth for the colours |
| `src/design/` | the navigation, the token reader, the contrast, and the writing rules |
| `src/data/` | the contract of the two data files, the loaders, and the scaffold fixtures |
| `src/pages/` | the pages that are not Starlight pages |
| `src/content/docs/docs/` | the Starlight collection, served under `/docs` |
| `tests/` | the tests of the package: contrast, writing rules, navigation, data states |
| `scripts/` | the scans a contributor runs by hand |

## The data files

`benchmarks/results.json` and `benchmarks/network.json` are the only inputs the build reads from
the repository root. While they do not exist, the two data routes show the scaffold fixtures of
`src/data/fixtures.ts` with a visible label, and the loaders keep the empty and the error state for
the moment the files appear.
