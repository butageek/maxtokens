import type { QuotaWindow, Usage } from '../types'
import type { DotStatus } from '../lib/format'
import { amount, clock, countdown, dotStatus, fetchedAgo, isLimited, isStale, tone } from '../lib/format'
import { AlertIcon } from './icons'

const FILL: Record<ReturnType<typeof tone>, string> = {
  ok: 'bg-emerald-500',
  warn: 'bg-amber-500',
  danger: 'bg-rose-500',
}

/** The status dot before a provider's name (`lib/format.ts` `dotStatus`). */
const DOT: Record<DotStatus, string> = {
  ok: 'bg-emerald-500',
  warn: 'bg-amber-500',
  error: 'bg-rose-500',
  waiting: 'animate-pulse bg-slate-400 dark:bg-slate-600',
}

/** The providers, one block each, hairlines in between. */
export function ProviderList({ usage, now }: { usage: Usage[]; now: number }) {
  return (
    <section className="divide-y divide-slate-200/90 dark:divide-slate-700/70">
      {usage.map((u) => (
        <Provider key={u.provider} usage={u} now={now} />
      ))}
    </section>
  )
}

/** One provider: a single header line (status dot, name, plan, "12s ago"),
 * the latest error if any, then one compact row per quota window. */
function Provider({ usage, now }: { usage: Usage; now: number }) {
  const stale = isStale(usage, now)
  const status = dotStatus(usage, now)
  return (
    <section className="px-3 py-2" aria-label={usage.name}>
      <header className="flex h-7 items-center gap-2">
        <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${DOT[status]}`} title={`${usage.name}: ${status}`} />
        <h2 className="truncate text-[13px] font-medium">{usage.name}</h2>
        {usage.plan && <span className="chip chip-plan">{usage.plan}</span>}
        <Freshness stale={stale} ago={fetchedAgo(usage.fetched_at, now)} error={!!usage.error} />
      </header>
      {usage.error && <ErrorLine text={usage.error} />}
      {usage.windows.length === 0 ? (
        <p className="py-0.5 text-xs text-slate-500 dark:text-slate-400">{usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}</p>
      ) : (
        <ul>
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
      className="mt-1 mb-1.5 flex items-start gap-1.5 text-[11px] leading-snug wrap-anywhere text-rose-600 select-text dark:text-rose-400"
    >
      <AlertIcon className="mt-px h-3 w-3 shrink-0" />
      <span>{text}</span>
    </p>
  )
}

function Freshness({ stale, ago, error }: { stale: boolean; ago: string | null; error: boolean }) {
  if (!ago) {
    return <span className="ml-auto shrink-0 text-[11px] text-slate-400 dark:text-slate-500">{error ? 'failed' : 'loading…'}</span>
  }
  if (stale) {
    return (
      <span
        className="ml-auto shrink-0 text-[11px] font-medium text-amber-600 dark:text-amber-400"
        title={`Stale: last reading is ${ago}, older than twice the poll interval`}
      >
        stale · {ago}
      </span>
    )
  }
  return (
    <span className="ml-auto shrink-0 text-[11px] text-slate-400 dark:text-slate-500" title={error ? 'Latest refresh failed; showing the last good reading' : `Updated ${ago}`}>
      {ago}
    </span>
  )
}

/** One quota window on one line: label · thin bar · % left · reset text.
 * Counters and the exact reset time sit in the row's tooltip. */
function WindowRow({ window, now }: { window: QuotaWindow; now: number }) {
  const t = tone(window)
  const limited = isLimited(window)
  const resets = countdown(window.resets_at, now)
  const at = clock(window.resets_at)
  const counters = amount(window)
  const resetText = window.resets_at
    ? resets === 'now'
      ? 'now'
      : resets
        ? `in ${resets}`
        : 'no reset'
    : window.scope === 'tools'
      ? 'monthly'
      : 'no reset'
  const tip = [counters, at ? `Resets ${at}` : null].filter(Boolean).join(' · ')
  return (
    <li className="grid h-6 grid-cols-[5rem_1fr_2.5rem_4.25rem] items-center gap-2" title={tip || undefined}>
      <div className="truncate text-xs font-medium">{window.label}</div>
      <div
        className="h-1 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700"
        role="progressbar"
        aria-label={`${window.label}: ${Math.round(window.remaining_percent)}% left${limited ? ' (limited)' : ''}`}
        aria-valuenow={Math.round(window.remaining_percent)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div
          className={`h-full rounded-full transition-[width] duration-500 ${FILL[t]}`}
          style={{ width: `${Math.min(100, Math.max(1.5, window.remaining_percent))}%` }}
        />
      </div>
      <div className="text-right">
        {limited ? (
          <span className="text-[11px] font-semibold text-rose-600 dark:text-rose-400">limited</span>
        ) : (
          <span className={`text-[13px] font-semibold tabular-nums ${t === 'ok' ? '' : 'text-amber-600 dark:text-amber-400'}`}>
            {Math.round(window.remaining_percent)}%
          </span>
        )}
      </div>
      <div className="truncate text-right text-[11px] text-slate-400 tabular-nums dark:text-slate-500">{resetText}</div>
    </li>
  )
}
