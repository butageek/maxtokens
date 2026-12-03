import type { QuotaWindow, Usage } from '../types'
import { amount, clock, countdown, fetchedAgo, isLimited, isStale, tone } from '../lib/format'
import { AlertIcon } from './icons'

const BAR: Record<ReturnType<typeof tone>, string> = {
  ok: 'bg-emerald-500',
  warn: 'bg-amber-500',
  danger: 'bg-rose-500',
}

/** One provider: name, plan, freshness, the latest error, and a labelled bar
 * per quota window with what is left and when it resets. */
export function ProviderCard({ usage, now }: { usage: Usage; now: number }) {
  const stale = isStale(usage, now)
  const ago = fetchedAgo(usage.fetched_at, now)
  return (
    <section className="card p-4" aria-label={usage.name}>
      <header className="mb-3 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="truncate text-sm font-semibold">{usage.name}</h2>
          {usage.plan && <span className="badge">{usage.plan}</span>}
        </div>
        <Freshness stale={stale} ago={ago} error={!!usage.error} />
      </header>

      {usage.error && <ErrorLine text={usage.error} />}

      {usage.windows.length === 0 ? (
        <p className="py-1 text-sm text-slate-500 dark:text-slate-400">
          {usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}
        </p>
      ) : (
        <ul className="flex flex-col gap-3">
          {usage.windows.map((w) => (
            <WindowRow key={w.id} window={w} now={now} />
          ))}
        </ul>
      )}
    </section>
  )
}

/** An inline, copyable error line (the latest fetch's). */
export function ErrorLine({ text }: { text: string }) {
  return (
    <p
      role="alert"
      className="mb-3 flex items-start gap-2 rounded-md bg-rose-50 px-2 py-2 text-xs wrap-anywhere text-rose-700 select-text dark:bg-rose-500/10 dark:text-rose-300"
    >
      <AlertIcon className="mt-0.5 h-4 w-4 shrink-0" />
      <span>{text}</span>
    </p>
  )
}

function Freshness({ stale, ago, error }: { stale: boolean; ago: string | null; error: boolean }) {
  if (!ago) {
    return (
      <span className="shrink-0 text-xs text-slate-500 dark:text-slate-400">{error ? 'failed' : 'loading…'}</span>
    )
  }
  if (stale) {
    return (
      <span
        className="shrink-0 text-xs font-medium text-amber-600 dark:text-amber-400"
        title={`Last reading is ${ago}, older than twice the poll interval`}
      >
        stale · {ago}
      </span>
    )
  }
  return (
    <span className="shrink-0 text-xs text-slate-500 dark:text-slate-400" title={error ? 'Latest refresh failed; showing the last good reading' : undefined}>
      updated {ago}
    </span>
  )
}

/** One quota window: label (and counters), bar, percent left, reset countdown. */
function WindowRow({ window, now }: { window: QuotaWindow; now: number }) {
  const t = tone(window)
  const limited = isLimited(window)
  const resets = countdown(window.resets_at, now)
  const at = clock(window.resets_at)
  const counters = amount(window)
  const resetText = window.resets_at
    ? resets === 'now'
      ? 'resets now'
      : `resets in ${resets}`
    : window.scope === 'tools'
      ? 'monthly allowance'
      : 'no reset time'
  return (
    <li className="grid grid-cols-[6.5rem_1fr_auto] items-center gap-4">
      <div className="min-w-0">
        <div className="truncate font-medium">{window.label}</div>
        {counters && <div className="truncate text-xs text-slate-500 dark:text-slate-400">{counters}</div>}
      </div>
      <div>
        <div
          className="h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700"
          role="progressbar"
          aria-label={`${window.label}: ${Math.round(window.used_percent)}% used`}
          aria-valuenow={Math.round(window.used_percent)}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <div className={`h-full rounded-full transition-[width] duration-500 ${BAR[t]}`} style={{ width: `${Math.min(100, Math.max(1.5, window.used_percent))}%` }} />
        </div>
        <div className="mt-1 truncate text-xs text-slate-500 dark:text-slate-400" title={at ? `Resets ${at}` : undefined}>
          {resetText}
        </div>
      </div>
      <div className="w-12 text-right">
        {limited ? (
          <span className="badge badge-danger">limited</span>
        ) : (
          <>
            <div className={`text-base font-semibold tabular-nums ${t === 'ok' ? '' : 'text-amber-600 dark:text-amber-400'}`}>
              {Math.round(window.remaining_percent)}%
            </div>
            <div className="text-xs text-slate-500 dark:text-slate-400">left</div>
          </>
        )}
      </div>
    </li>
  )
}
