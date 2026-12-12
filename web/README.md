# web

The public portal: Astro with Starlight, React islands, Tailwind, TypeScript
(`FRONTEND_SPEC.md`, a local planning file that is not tracked).

- Routes: `/`, `/benchmarks`, `/network`, plus the docs pages generated from `docs/`.
- The build reads only `docs/`, `benchmarks/results.json`, and `benchmarks/network.json`.
- Text rules of `CONTRIBUTING.md` ("Writing") are scanned in CI.

CM-25 adds the scaffold and the first deploy; CM-26 and CM-27 add the two data routes. The pipeline
job `web` starts running when `package.json` exists.
