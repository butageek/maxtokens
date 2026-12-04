// Elevated Windows 11 Mica provider cards: each provider sits in its own
// card with a presence dot, name, optional plan pill, freshness, inline error
// bar when a fetch failed, and Design 1's stacked quota rows (label + bold %
// above a 6 px rounded-pill bar + reset countdown).

import { Hint } from '@/components/fluent/hint'
import { MessageBar } from '@/components/fluent/message-bar'
import { Badge } from '@/components/ui/badge'
import { Progress } from '@/components/ui/progress'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { amount, clock, countdown, dotStatus, fetchedAgo, isLimited, isStale, shortError, tone } from '@/lib/format'
import { cn } from '@/lib/utils'
import type { QuotaWindow, Usage } from '@/types'
import { PresenceDot } from './PresenceDot'

const FILL = {
  ok: 'bg-primary',
  warn: 'bg-caution',
  danger: 'bg-danger',
} as const

const PERCENT = {
  ok: 'text-text-primary',
  warn: 'text-caution-fg',
  danger: 'text-danger-fg',
} as const

export function ProviderList({ usage, now }: { usage: Usage[]; now: number }) {
  return (
    <section className="flex flex-col gap-2.5 px-3 pt-1 pb-3" aria-label="Usage">
      {usage.map((u) => (
        <ProviderCard key={u.provider} usage={u} now={now} />
      ))}
    </section>
  )
}

function ProviderCard({ usage, now }: { usage: Usage; now: number }) {
  const stale = isStale(usage, now)
  const status = dotStatus(usage, now)
  return (
    <section
      className="rounded-lg border border-stroke bg-surface-card px-3.5 py-3 shadow-card"
      aria-label={usage.name}
    >
      <header className="flex items-center gap-2">
        <PresenceDot usage={usage} now={now} />
        <h2 className="truncate text-sm font-semibold text-text-primary">{usage.name}</h2>
        {usage.plan && <Badge variant="subtle">{usage.plan}</Badge>}
        <Freshness stale={stale} ago={fetchedAgo(usage.fetched_at, now)} error={!!usage.error} waiting={status === 'waiting'} />
      </header>
      {usage.error && (
        <Hint text={usage.error} side="bottom">
          <MessageBar intent="danger" className="mt-2">
            {shortError(usage.error)}
          </MessageBar>
        </Hint>
      )}
      {usage.windows.length === 0 ? (
        <p className="mt-2 text-xs text-text-secondary">{usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}</p>
      ) : (
        <ul className="mt-2.5 flex flex-col gap-2.5">
          {usage.windows.map((w) => (
            <WindowRow key={w.id} window={w} now={now} />
          ))}
        </ul>
      )}
    </section>
  )
}

function Freshness({ stale, ago, error, waiting }: { stale: boolean; ago: string | null; error: boolean; waiting: boolean }) {
  let hint: string | null = null
  let text: string
  if (!ago) {
    text = error ? 'failed' : 'loading…'
    hint = error ? 'The latest fetch failed; nothing has been read yet' : 'Waiting for the first reading'
  } else if (stale) {
    text = `stale · ${ago}`
    hint = `Stale: the last reading is ${ago} old, more than twice the poll interval`
  } else {
    text = ago
    hint = error ? 'Latest refresh failed; showing the last good reading' : `Updated ${ago}`
  }
  return (
    <Hint text={hint}>
      <span
        className={cn(
          'ml-auto shrink-0 text-xs tabular-nums',
          stale ? 'font-semibold text-caution-fg' : 'text-text-tertiary',
          waiting && 'motion-safe:animate-pulse',
        )}
      >
        {text}
      </span>
    </Hint>
  )
}

/** Design 1 quota window: label (+ optional inline counter) & % on top,
 * 6 px rounded-pill bar & reset countdown on the bottom. */
function WindowRow({ window, now }: { window: QuotaWindow; now: number }) {
  const t = tone(window)
  const limited = isLimited(window)
  const resets = countdown(window.resets_at, now)
  const at = clock(window.resets_at)
  const counters = amount(window)
  const resetText = window.resets_at
    ? resets === 'now'
      ? 'resets now'
      : resets
        ? `in ${resets}`
        : 'no reset'
    : window.scope === 'tools'
      ? 'monthly'
      : 'no reset'
  const tip = [counters, at ? `Resets ${at}` : null].filter(Boolean).join(' · ')
  const pct = Math.round(window.remaining_percent)

  const row = (
    <li className="flex flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2">
        <div className="flex min-w-0 items-baseline gap-1.5">
          <span className="truncate text-sm font-medium text-text-primary">{window.label}</span>
          {counters && <span className="truncate text-xs text-text-tertiary tabular-nums">{counters}</span>}
        </div>
        {limited ? (
          <Badge variant="danger" className="h-4.5 px-1.5 text-[11px]">
            limited
          </Badge>
        ) : (
          <span className={cn('shrink-0 text-sm font-semibold tabular-nums', PERCENT[t])}>{pct}%</span>
        )}
      </div>
      <div className="flex items-center gap-2.5">
        <Progress
          value={window.remaining_percent}
          aria-label={`${window.label}: ${pct}% left${limited ? ' (limited)' : ''}`}
          className={cn('h-1.5 flex-1', limited && 'border border-danger-border bg-danger-bg')}
          indicatorClassName={cn('rounded-full', FILL[t])}
        />
        <span className="shrink-0 text-xs text-text-tertiary tabular-nums">{resetText}</span>
      </div>
    </li>
  )

  if (!tip) return row
  return (
    <Tooltip>
      <TooltipTrigger asChild>{row}</TooltipTrigger>
      <TooltipContent>
        {counters && <span className="block">{counters}</span>}
        {at && <span className="block text-text-tertiary">Resets {at}</span>}
      </TooltipContent>
    </Tooltip>
  )
}
