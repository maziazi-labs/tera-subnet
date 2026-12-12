/*
 * Loaders for the two data files of the portal. The build reads them from the repository root;
 * when they are missing the routes fall back to the scaffold fixtures and say so.
 */
import { existsSync, readFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { cwd } from 'node:process';
import type { BenchmarkResults, NetworkSnapshot } from './contract';
import { fixtureBenchmarkResults, fixtureNetworkSnapshot } from './fixtures';

/**
 * The repository root: the ancestor of the given folder that holds the `benchmarks` data and the
 * workspace manifest. The build bundles this module into the output, so the path of the module is
 * the path of the bundle and not the path of this file; the root is found from the working
 * directory of the build instead, which is the `web` package inside the repository.
 */
export function findRepositoryRoot(start: string = cwd()): string {
  let directory = resolve(start);
  for (;;) {
    if (existsSync(join(directory, 'benchmarks')) && existsSync(join(directory, 'Cargo.toml'))) {
      return directory;
    }
    const parent = dirname(directory);
    if (parent === directory) {
      break;
    }
    directory = parent;
  }
  // The markers are missing, so the package sits directly below the repository root.
  return basename(resolve(start)) === 'web' ? resolve(start, '..') : resolve(start);
}

/** The repository root the build reads the two data files from. */
export const REPO_ROOT = findRepositoryRoot();

export type DataSource = 'measured' | 'fixture';

export type LoadState<T> =
  | { readonly status: 'ok'; readonly source: DataSource; readonly data: T }
  | { readonly status: 'empty'; readonly message: string }
  | { readonly status: 'error'; readonly message: string };

function readJson(path: string): unknown {
  return JSON.parse(readFileSync(path, 'utf8'));
}

/**
 * The measured benchmark results. Empty when the run has not written the file yet, error when the
 * file cannot be read or does not hold the expected shape.
 */
export function loadBenchmarkResults(repoRoot: string = REPO_ROOT): LoadState<BenchmarkResults> {
  const path = join(repoRoot, 'benchmarks', 'results.json');
  if (!existsSync(path)) {
    return {
      status: 'empty',
      message: 'The measured run has not written benchmarks/results.json yet.',
    };
  }
  try {
    const parsed = readJson(path) as Partial<BenchmarkResults>;
    if (!Array.isArray(parsed.tasks)) {
      return {
        status: 'error',
        message: 'benchmarks/results.json does not hold a list of tasks.',
      };
    }
    return {
      status: 'ok',
      source: 'measured',
      data: parsed as BenchmarkResults,
    };
  } catch (error) {
    return {
      status: 'error',
      message: `benchmarks/results.json could not be read: ${(error as Error).message}`,
    };
  }
}

/** The chain snapshot of the Bittensor testnet. */
export function loadNetworkSnapshot(repoRoot: string = REPO_ROOT): LoadState<NetworkSnapshot> {
  const path = join(repoRoot, 'benchmarks', 'network.json');
  if (!existsSync(path)) {
    return {
      status: 'empty',
      message: 'The chain snapshot has not written benchmarks/network.json yet.',
    };
  }
  try {
    const parsed = readJson(path) as Partial<NetworkSnapshot>;
    if (typeof parsed.netuid !== 'number' || parsed.network !== 'test') {
      return {
        status: 'error',
        message: 'benchmarks/network.json does not hold a Bittensor testnet snapshot.',
      };
    }
    return {
      status: 'ok',
      source: 'measured',
      data: parsed as NetworkSnapshot,
    };
  } catch (error) {
    return {
      status: 'error',
      message: `benchmarks/network.json could not be read: ${(error as Error).message}`,
    };
  }
}

/** The benchmark results for the page: the measured file when it exists, the fixture otherwise. */
export function benchmarkResultsForPage(repoRoot: string = REPO_ROOT): LoadState<BenchmarkResults> {
  const measured = loadBenchmarkResults(repoRoot);
  if (measured.status === 'ok') {
    return measured;
  }
  return { status: 'ok', source: 'fixture', data: fixtureBenchmarkResults };
}

/** The network snapshot for the page: the measured file when it exists, the fixture otherwise. */
export function networkSnapshotForPage(repoRoot: string = REPO_ROOT): LoadState<NetworkSnapshot> {
  const measured = loadNetworkSnapshot(repoRoot);
  if (measured.status === 'ok') {
    return measured;
  }
  return { status: 'ok', source: 'fixture', data: fixtureNetworkSnapshot };
}
