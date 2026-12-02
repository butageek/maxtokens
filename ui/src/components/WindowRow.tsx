import type { QuotaWindow } from '../types'
import { amount, clock, countdown, isLimited, tone } from '../lib/format'

const BAR: Record<ReturnType<typeof tone>, string> = {
  ok: 'bg-emerald-500',
  warn: 'bg-amber-500',
  danger: 'bg-rose-500',
}

/** One quota window: label, bar, percent left, reset countdown. */
export function WindowRow({ window, now }: { window: QuotaWindow; now: number }) {
  const t = tone(window)
  const resets = countdown(window.resets_at, now)
  const at = clock(window.resets_at)
  const counters = amount(window)
  return (
    <li className="grid grid-cols-[5.5rem_1fr_auto] items-center gap-x-3 gap-y-0.5 py-1.5">
      <div className="min-w-0">
        <div className="truncate font-medium text-slate-800 dark:text-slate-100">{window.label}</div>
        {counters && <div className="truncate text-[11px] text-slate-500 dark:text-slate-400">{counters}</div>}
      </div>
      <div className="flex flex-col gap-1">
        <div
          className="h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700"
          role="progressbar"
          aria-label={`${window.label}: ${Math.round(window.used_percent)}% used`}
          aria-valuenow={Math.round(window.used_percent)}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <div className={`h-full rounded-full ${BAR[t]}`} style={{ width: `${Math.max(2, window.used_percent)}%` }} />
        </div>
        <div className="text-[11px] text-slate-500 dark:text-slate-400" title={at ? `Resets ${at}` : undefined}>
          {window.resets_at ? (resets ? `resets ${resets}` : '') : window.scope === 'tools' ? 'monthly allowance' : 'no reset time'}
        </div>
      </div>
      <div className="text-right">
        {isLimited(window) ? (
          <span className="rounded bg-rose-500/15 px-1.5 py-0.5 text-[11px] font-semibold uppercase tracking-wide text-rose-600 dark:text-rose-400">
            limited
          </span>
        ) : (
          <span className={`tabular-nums font-semibold ${t === 'warn' ? 'text-amber-600 dark:text-amber-400' : t === 'danger' ? 'text-rose-600 dark:text-rose-400' : 'text-slate-800 dark:text-slate-100'}`}>
            {Math.round(window.remaining_percent)}%
          </span>
        )}
        {!isLimited(window) && <div className="text-[11px] text-slate-500 dark:text-slate-400">left</div>}
      </div>
    </li>
  )
}
