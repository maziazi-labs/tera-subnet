import { useState } from 'react';

export interface SqlDiffProps {
  /** SQL of the wasteful plan. */
  readonly anchorSql: string;
  /** SQL of the optimised plan. */
  readonly bestSql: string;
  /** Buffers read by the wasteful plan. */
  readonly anchorBuffers: number;
  /** Buffers read by the optimised plan. */
  readonly bestBuffers: number;
  /** The index statement the optimiser proposes. */
  readonly indexDdl: string;
  /** Label of the wasteful plan. */
  readonly anchorLabel: string;
  /** Label of the optimised plan. */
  readonly bestLabel: string;
}

type View = 'anchor' | 'best';

/**
 * The SQL and Buffer I/O diff panel of the home hero. One focus per viewport: the two plans are
 * shown one at a time, the reader chooses which one.
 */
export default function SqlDiff({
  anchorSql,
  bestSql,
  anchorBuffers,
  bestBuffers,
  indexDdl,
  anchorLabel,
  bestLabel,
}: SqlDiffProps) {
  const [view, setView] = useState<View>('best');
  const isAnchor = view === 'anchor';
  const sql = isAnchor ? anchorSql : bestSql;
  const buffers = isAnchor ? anchorBuffers : bestBuffers;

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
          <dt className="text-ink-muted">Shared hit blocks</dt>
          <dd className="text-lg">{buffers}</dd>
        </div>
        <div>
          <dt className="text-ink-muted">Read blocks</dt>
          <dd className="text-lg">{buffers}</dd>
        </div>
      </dl>

      {indexDdl.length > 0 ? (
        <div className="mt-4">
          <h3 className="text-sm font-semibold">The statement the optimiser proposes</h3>
          <pre className="mt-2 overflow-x-auto rounded-block border border-border bg-surface p-3 font-mono text-sm">
            <code>{indexDdl}</code>
          </pre>
        </div>
      ) : null}
    </section>
  );
}
