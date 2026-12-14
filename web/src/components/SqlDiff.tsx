import { useState } from 'react';
import { usesConcurrently } from '../data/benchmarks';
import { formatReduction } from '../data/format';

export interface SqlDiffProps {
  /** SQL of the wasteful plan. */
  readonly anchorSql: string;
  /** SQL of the optimised plan. */
  readonly bestSql: string;
  /** Buffer I/O of the wasteful plan. */
  readonly anchorBuffers: number;
  /** Buffer I/O of the optimised plan. */
  readonly bestBuffers: number;
  /** The index statements the optimiser proposes. */
  readonly indexStatements: readonly string[];
  /** The evidence that the rewrite was tested for equivalence. */
  readonly equivalence?: string;
  /** Label of the wasteful plan. */
  readonly anchorLabel: string;
  /** Label of the optimised plan. */
  readonly bestLabel: string;
}

type View = 'anchor' | 'best';

/**
 * The SQL and Buffer I/O diff panel of the home hero. One focus per viewport: the two plans are
 * shown one at a time, the reader chooses which one. The measured file holds one Buffer I/O
 * number per plan, so every label names the plan it belongs to.
 */
export default function SqlDiff({
  anchorSql,
  bestSql,
  anchorBuffers,
  bestBuffers,
  indexStatements,
  equivalence,
  anchorLabel,
  bestLabel,
}: SqlDiffProps) {
  const [view, setView] = useState<View>('best');
  const isAnchor = view === 'anchor';
  const sql = isAnchor ? anchorSql : bestSql;

  return (
    <section
      aria-label="Query plan comparison"
      className="rounded-block border border-border bg-surface-secondary p-4"
    >
      <div className="flex flex-wrap gap-2" role="group" aria-label="Plan to show">
        <button
          type="button"
          aria-pressed={isAnchor}
          onClick={() => setView('anchor')}
          className={
            'min-h-11 rounded-control border px-3 py-2 font-mono text-sm ' +
            (isAnchor
              ? 'border-diff-wasteful bg-surface text-diff-wasteful'
              : 'border-border bg-surface text-ink-muted')
          }
        >
          {anchorLabel}
        </button>
        <button
          type="button"
          aria-pressed={!isAnchor}
          onClick={() => setView('best')}
          className={
            'min-h-11 rounded-control border px-3 py-2 font-mono text-sm ' +
            (!isAnchor
              ? 'border-diff-optimised bg-surface text-diff-optimised'
              : 'border-border bg-surface text-ink-muted')
          }
        >
          {bestLabel}
        </button>
      </div>

      <pre className="mt-4 overflow-x-auto rounded-block border border-border bg-surface p-3 font-mono text-sm">
        <code>{sql}</code>
      </pre>

      <dl className="mt-4 grid grid-cols-2 gap-4 font-mono text-sm">
        <div>
          <dt className="text-ink-muted">Buffer I/O, {anchorLabel}</dt>
          <dd className="text-lg">{anchorBuffers}</dd>
        </div>
        <div>
          <dt className="text-ink-muted">Buffer I/O, {bestLabel}</dt>
          <dd className="text-lg">{bestBuffers}</dd>
        </div>
        <div className="col-span-2">
          <dt className="text-ink-muted">Reduction of the Buffer I/O</dt>
          <dd className="text-lg">{formatReduction(anchorBuffers, bestBuffers)}</dd>
        </div>
      </dl>

      {equivalence ? <p className="mt-3 text-sm text-ink-muted">{equivalence}</p> : null}

      {indexStatements.length > 0 ? (
        <div className="mt-4">
          <h3 className="text-sm font-semibold">The index DDL the optimiser recommends</h3>
          {indexStatements.map((statement) => (
            <div key={statement} className="mt-2">
              <pre className="overflow-x-auto rounded-block border border-border bg-surface p-3 font-mono text-sm">
                <code>{statement}</code>
              </pre>
              <p className="mt-2 text-sm text-ink-muted">
                {usesConcurrently(statement)
                  ? 'The statement builds the index with CREATE INDEX CONCURRENTLY, so the table stays writable while the index is built.'
                  : 'The statement does not build the index concurrently. Add CREATE INDEX CONCURRENTLY before you run it on a table that takes writes.'}
              </p>
            </div>
          ))}
        </div>
      ) : null}
    </section>
  );
}
