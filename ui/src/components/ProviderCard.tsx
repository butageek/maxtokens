import type { Usage } from '../types'
import { fetchedAgo, isStale } from '../lib/format'
import { WindowRow } from './WindowRow'

/** One provider: name, plan, freshness, error, and a row per quota window. */
export function ProviderCard({ usage, now }: { usage: Usage; now: number }) {
  const stale = isStale(usage, now)
  const ago = fetchedAgo(usage.fetched_at, now)
  return (
    <section className="rounded-xl border border-slate-200 bg-white/80 p-3 shadow-sm dark:border-slate-700 dark:bg-slate-900/70">
      <header className="mb-1 flex items-baseline justify-between gap-2">
        <h2 className="min-w-0 truncate text-sm font-semibold text-slate-900 dark:text-slate-50">
          {usage.name}
          {usage.plan && <span className="ml-2 rounded bg-sky-500/15 px-1.5 py-0.5 text-[11px] font-medium text-sky-700 dark:text-sky-300">{usage.plan}</span>}
        </h2>
        <Freshness stale={stale} ago={ago} error={!!usage.error} />
      </header>

      {usage.error && (
        <p className="mb-1 rounded bg-rose-500/10 px-2 py-1 text-[11px] break-words text-rose-700 dark:text-rose-300" title={usage.error}>
          {usage.error}
        </p>
      )}

      {usage.windows.length === 0 ? (
        <p className="py-2 text-[12px] text-slate-500 dark:text-slate-400">{usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}</p>
      ) : (
        <ul className="divide-y divide-slate-100 dark:divide-slate-800">
          {usage.windows.map((w) => (
            <WindowRow key={w.id} window={w} now={now} />
          ))}
        </ul>
      )}
    </section>
  )
}

function Freshness({ stale, ago, error }: { stale: boolean; ago: string | null; error: boolean }) {
  if (!ago) {
    return <span className="shrink-0 text-[11px] text-slate-400">{error ? 'failed' : 'loading…'}</span>
  }
  if (stale) {
    return (
      <span
        className="shrink-0 text-[11px] font-medium text-amber-600 dark:text-amber-400"
        title={`Last reading is ${ago}, older than twice the poll interval`}
      >
        ● stale · {ago}
      </span>
    )
  }
  return <span className="shrink-0 text-[11px] text-slate-500 dark:text-slate-400">updated {ago}</span>
}
