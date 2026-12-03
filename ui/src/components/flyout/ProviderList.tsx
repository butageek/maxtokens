// The providers, one block each with a hairline between: a header row (the
// status dot, the name, the plan as a tag, how fresh the reading is), the
// latest error as an inline message bar when the fetch failed, then one line
// per quota window — label, a thin bar of what is left, the percentage, when
// it resets; the counters and the exact reset time rest in the row's tooltip.

import { Hint } from '@/components/fluent/hint'
import { MessageBar } from '@/components/fluent/message-bar'
import { Badge } from '@/components/ui/badge'
import { Progress } from '@/components/ui/progress'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { amount, clock, countdown, dotStatus, fetchedAgo, isLimited, isStale, shortError, tone } from '@/lib/format'
import { cn } from '@/lib/utils'
import type { QuotaWindow, Usage } from '@/types'
import { PresenceDot } from './PresenceDot'

/** The bar fill by tone: plenty left is the brand colour, low is caution, nearly out is danger. */
const FILL = {
  ok: 'bg-primary',
  warn: 'bg-caution',
  danger: 'bg-danger',
} as const

/** The percentage's colour: primary when plenty is left, else the tone's text colour. */
const PERCENT = {
  ok: 'text-text-primary',
  warn: 'text-caution-fg',
  danger: 'text-danger-fg',
} as const

export function ProviderList({ usage, now }: { usage: Usage[]; now: number }) {
  return (
    <section className="divide-y divide-stroke" aria-label="Usage">
      {usage.map((u) => (
        <Provider key={u.provider} usage={u} now={now} />
      ))}
    </section>
  )
}

function Provider({ usage, now }: { usage: Usage; now: number }) {
  const stale = isStale(usage, now)
  const status = dotStatus(usage, now)
  return (
    <section className="px-3 pt-2 pb-2.5" aria-label={usage.name}>
      <header className="flex h-6 items-center gap-2">
        <PresenceDot usage={usage} now={now} />
        <h2 className="truncate text-sm font-semibold">{usage.name}</h2>
        {usage.plan && <Badge variant="outline">{usage.plan}</Badge>}
        <Freshness stale={stale} ago={fetchedAgo(usage.fetched_at, now)} error={!!usage.error} waiting={status === 'waiting'} />
      </header>
      {usage.error && (
        <Hint text={usage.error} side="bottom">
          <MessageBar intent="danger" className="mt-1.5">
            {shortError(usage.error)}
          </MessageBar>
        </Hint>
      )}
      {usage.windows.length === 0 ? (
        <p className="pt-0.5 text-xs text-text-secondary">{usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}</p>
      ) : (
        <ul className="pt-0.5">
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

/** One quota window on one line: label · thin bar · % left · reset text. */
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
  const pct = Math.round(window.remaining_percent)
  const row = (
    <li className="grid h-6 grid-cols-[5rem_1fr_2.5rem_4.25rem] items-center gap-2">
      <div className="truncate text-xs font-medium">{window.label}</div>
      <Progress
        value={window.remaining_percent}
        aria-label={`${window.label}: ${pct}% left${limited ? ' (limited)' : ''}`}
        className="h-0.5"
        indicatorClassName={FILL[t]}
      />
      <div className="text-right">
        {limited ? (
          <span className="text-xs font-semibold text-danger-fg">limited</span>
        ) : (
          <span className={cn('text-sm font-semibold tabular-nums', PERCENT[t])}>{pct}%</span>
        )}
      </div>
      <div className="truncate text-right text-xs text-text-tertiary tabular-nums">{resetText}</div>
    </li>
  )
  if (!tip) return row
  return (
    <Tooltip>
      <TooltipTrigger asChild>{row}</TooltipTrigger>
      <TooltipContent>
        <span className="block">{counters}</span>
        {at && <span className="block text-text-tertiary">Resets {at}</span>}
      </TooltipContent>
    </Tooltip>
  )
}
