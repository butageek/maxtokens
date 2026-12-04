// Notion/Orca-inspired provider views:
// - Detailed: hairline-separated provider sections with full quota breakdowns.
// - Compact: single-line summary rows with tightest reset countdown, mini
//   progress pill, percentage, and chevron to drill into a provider detail view.
// - ProviderDetail: focused single-provider view with a back button, freshness
//   subtitle ("Updated just now"), and full quota breakdown.

import { Hint } from '@/components/fluent/hint'
import {
  ArrowClockwise16Regular,
  ChevronLeft16Regular,
  ChevronRight12Regular,
  Settings16Regular,
} from '@/components/fluent/icons'
import { MessageBar } from '@/components/fluent/message-bar'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Progress } from '@/components/ui/progress'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { FlyoutMode, QuotaMetric } from '@/data/prefs'
import {
  amount,
  clock,
  countdown,
  dotStatus,
  fetchedAgo,
  isLimited,
  isStale,
  shortError,
  tightest,
  tone,
  updatedPhrase,
  windowPercent,
} from '@/lib/format'
import { cn } from '@/lib/utils'
import type { ProviderId, QuotaWindow, Usage } from '@/types'
import { MetricToggle } from './AppBar'
import { ProviderIcon } from './ProviderIcon'

const FILL = {
  ok: 'bg-bar-ok',
  warn: 'bg-caution',
  danger: 'bg-danger',
} as const

const COMPACT_FILL = {
  ok: 'bg-bar-neutral',
  warn: 'bg-caution',
  danger: 'bg-danger',
} as const

const PERCENT = {
  ok: 'text-text-primary',
  warn: 'text-caution-fg',
  danger: 'text-danger-fg',
} as const

export function ProviderList({
  usage,
  now,
  layout,
  metric,
  onSelect,
}: {
  usage: Usage[]
  now: number
  layout: FlyoutMode
  metric: QuotaMetric
  onSelect: (provider: ProviderId) => void
}) {
  if (layout === 'compact') {
    return (
      <section aria-label="Usage" className="p-1.5">
        <ul className="flex flex-col gap-0.5">
          {usage.map((u) => (
            <CompactRow key={u.provider} usage={u} now={now} metric={metric} onSelect={() => onSelect(u.provider)} />
          ))}
        </ul>
      </section>
    )
  }

  return (
    <section aria-label="Usage" className="divide-y divide-stroke">
      {usage.map((u) => (
        <DetailedSection key={u.provider} usage={u} now={now} metric={metric} />
      ))}
    </section>
  )
}

function DetailedSection({ usage, now, metric }: { usage: Usage; now: number; metric: QuotaMetric }) {
  const stale = isStale(usage, now)
  const status = dotStatus(usage, now)
  const phrase = updatedPhrase(usage.fetched_at, now)
  const ago = fetchedAgo(usage.fetched_at, now)

  return (
    <section className="px-3.5 py-3" aria-label={usage.name}>
      <header className="flex items-center gap-2">
        <ProviderIcon provider={usage.provider} name={usage.name} status={status} />
        <div className="flex min-w-0 flex-1 items-baseline gap-1.5">
          <h2 className="truncate text-sm font-semibold text-text-primary">{usage.name}</h2>
          {usage.plan && (
            <>
              <span className="text-xs text-text-tertiary" aria-hidden="true">
                ·
              </span>
              <span className="shrink-0 text-xs text-text-secondary">{usage.plan}</span>
            </>
          )}
        </div>
        <Freshness stale={stale} phrase={phrase} ago={ago} error={!!usage.error} waiting={status === 'waiting'} />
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
        <ul className="mt-2.5 flex flex-col gap-3">
          {usage.windows.map((w) => (
            <WindowRow key={w.id} window={w} now={now} metric={metric} />
          ))}
        </ul>
      )}
    </section>
  )
}

function CompactRow({
  usage,
  now,
  metric,
  onSelect,
}: {
  usage: Usage
  now: number
  metric: QuotaMetric
  onSelect: () => void
}) {
  const status = dotStatus(usage, now)
  const worst = tightest(usage)
  const t = worst ? tone(worst) : 'ok'
  const limited = worst ? isLimited(worst) : false
  const resets = worst ? countdown(worst.resets_at, now) : null
  const resetText = worst
    ? worst.resets_at
      ? resets === 'now'
        ? 'now'
        : (resets ?? '—')
      : worst.scope === 'tools'
        ? 'monthly'
        : ''
    : ''
  const value = worst ? windowPercent(worst, metric) : 0
  const pct = Math.round(value)

  return (
    <li>
      <button
        type="button"
        onClick={onSelect}
        className="group flex w-full cursor-default items-center gap-2.5 rounded-lg px-2 py-2 text-left transition-colors duration-100 hover:bg-subtle-hover active:bg-subtle-pressed"
      >
        <ProviderIcon provider={usage.provider} name={usage.name} status={status} />
        <span className="flex min-w-0 flex-1 items-baseline gap-1.5">
          <span className="truncate text-sm font-medium text-text-primary">{usage.name}</span>
          {usage.plan && (
            <>
              <span className="text-xs text-text-tertiary" aria-hidden="true">
                ·
              </span>
              <span className="shrink-0 text-xs text-text-secondary">{usage.plan}</span>
            </>
          )}
        </span>

        <span className="ml-auto flex shrink-0 items-center gap-2">
          {worst ? (
            <>
              {resetText && <span className="text-xs text-text-secondary tabular-nums">{resetText}</span>}
              <Progress
                value={value}
                aria-hidden="true"
                className={cn('h-1.5 w-10', limited && 'bg-danger-bg')}
                indicatorClassName={COMPACT_FILL[t]}
              />
              <span className={cn('w-8 text-right text-sm font-medium tabular-nums', PERCENT[t])}>{pct}%</span>
            </>
          ) : (
            <span className={cn('text-xs', usage.error ? 'text-danger-fg' : 'text-text-tertiary')}>
              {usage.error ? 'failed' : 'loading…'}
            </span>
          )}
          <ChevronRight12Regular className="size-3.5 text-text-tertiary transition-transform duration-100 group-hover:translate-x-0.5 group-hover:text-text-secondary" />
        </span>
      </button>
    </li>
  )
}

export function ProviderDetail({
  usage,
  now,
  metric,
  refreshing,
  onBack,
  onToggleMetric,
  onRefresh,
  onSettings,
}: {
  usage: Usage
  now: number
  metric: QuotaMetric
  refreshing: boolean
  onBack: () => void
  onToggleMetric: () => void
  onRefresh: () => void
  onSettings: () => void
}) {
  const stale = isStale(usage, now)
  const status = dotStatus(usage, now)
  const phrase = updatedPhrase(usage.fetched_at, now)

  let subtitle: string
  if (!phrase) {
    subtitle = usage.error ? 'Latest fetch failed' : 'Waiting for first reading…'
  } else if (stale) {
    subtitle = `Stale · updated ${phrase}`
  } else {
    subtitle = `Updated ${phrase}`
  }

  return (
    <section aria-label={usage.name}>
      <header className="border-b border-stroke px-3.5 pt-3 pb-2.5">
        <div className="flex items-center gap-1.5">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="subtle"
                size="icon-sm"
                className="-ml-1 size-6 text-text-secondary hover:text-text-primary"
                aria-label="Back to all providers"
                onClick={onBack}
              >
                <ChevronLeft16Regular className="size-4" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="bottom">All providers</TooltipContent>
          </Tooltip>

          <ProviderIcon provider={usage.provider} name={usage.name} status={status} />

          <div className="flex min-w-0 flex-1 items-baseline gap-1.5">
            <h1 className="truncate text-sm font-semibold text-text-primary">{usage.name}</h1>
            {usage.plan && (
              <>
                <span className="text-xs text-text-tertiary" aria-hidden="true">
                  ·
                </span>
                <span className="shrink-0 text-xs text-text-secondary">{usage.plan}</span>
              </>
            )}
          </div>

          <div className="ml-auto flex items-center gap-0.5">
            <MetricToggle metric={metric} onToggle={onToggleMetric} />
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="subtle"
                  size="icon-sm"
                  className="size-6 text-text-secondary hover:text-text-primary"
                  aria-label="Refresh"
                  disabled={refreshing}
                  onClick={onRefresh}
                >
                  <ArrowClockwise16Regular className={cn('size-3.5', refreshing && 'motion-safe:animate-spin')} />
                </Button>
              </TooltipTrigger>
              <TooltipContent side="bottom">Refresh</TooltipContent>
            </Tooltip>
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="subtle"
                  size="icon-sm"
                  className="size-6 text-text-secondary hover:text-text-primary"
                  aria-label="Settings"
                  onClick={onSettings}
                >
                  <Settings16Regular className="size-3.5" />
                </Button>
              </TooltipTrigger>
              <TooltipContent side="bottom">Settings</TooltipContent>
            </Tooltip>
          </div>
        </div>

        <p
          className={cn(
            'mt-1 pl-6 text-xs tabular-nums',
            stale ? 'font-medium text-caution-fg' : usage.error && !phrase ? 'text-danger-fg' : 'text-text-secondary',
          )}
        >
          {subtitle}
        </p>
      </header>

      <div className="px-3.5 py-3">
        {usage.error && (
          <Hint text={usage.error} side="bottom">
            <MessageBar intent="danger" className="mb-3">
              {shortError(usage.error)}
            </MessageBar>
          </Hint>
        )}

        {usage.windows.length === 0 ? (
          <p className="text-xs text-text-secondary">{usage.error ? 'No reading yet.' : 'Waiting for the first reading…'}</p>
        ) : (
          <ul className="flex flex-col gap-3.5">
            {usage.windows.map((w) => (
              <WindowRow key={w.id} window={w} now={now} metric={metric} />
            ))}
          </ul>
        )}
      </div>
    </section>
  )
}

function Freshness({
  stale,
  phrase,
  ago,
  error,
  waiting,
}: {
  stale: boolean
  phrase: string | null
  ago: string | null
  error: boolean
  waiting: boolean
}) {
  let hint: string | null = null
  let text: string
  if (!phrase || !ago) {
    text = error ? 'failed' : 'loading…'
    hint = error ? 'The latest fetch failed; nothing has been read yet' : 'Waiting for the first reading'
  } else if (stale) {
    text = `stale · ${ago}`
    hint = `Stale: the last reading is ${ago} old, more than twice the poll interval`
  } else {
    text = phrase
    hint = error ? 'Latest refresh failed; showing the last good reading' : `Updated ${ago}`
  }

  return (
    <Hint text={hint}>
      <span
        className={cn(
          'ml-auto shrink-0 text-xs tabular-nums',
          stale ? 'font-medium text-caution-fg' : error && !phrase ? 'text-danger-fg' : 'text-text-tertiary',
          waiting && 'motion-safe:animate-pulse',
        )}
      >
        {text}
      </span>
    </Hint>
  )
}

/** Orca/Notion-style quota window row: bold label + muted "· resets in …" on
 * the left, bold tabular % on the right, and a full-width rounded pill bar. */
function WindowRow({ window, now, metric }: { window: QuotaWindow; now: number; metric: QuotaMetric }) {
  const t = tone(window)
  const limited = isLimited(window)
  const resets = countdown(window.resets_at, now)
  const at = clock(window.resets_at)
  const counters = amount(window)

  const resetText = window.resets_at
    ? resets === 'now'
      ? 'resets now'
      : resets
        ? `resets in ${resets}`
        : 'no reset'
    : window.scope === 'tools'
      ? 'monthly'
      : 'no reset'

  const value = windowPercent(window, metric)
  const pct = Math.round(value)
  const usedPct = Math.round(window.used_percent)
  const leftPct = Math.round(window.remaining_percent)

  const row = (
    <li className="flex flex-col gap-1.5">
      <div className="flex items-baseline justify-between gap-2">
        <div className="flex min-w-0 items-baseline gap-1.5">
          <span className="shrink-0 text-sm font-semibold text-text-primary">{window.label}</span>
          <span className="text-xs text-text-tertiary" aria-hidden="true">
            ·
          </span>
          <span className="truncate text-xs text-text-secondary tabular-nums">{resetText}</span>
        </div>
        {limited ? (
          <Badge variant="danger">limited</Badge>
        ) : (
          <span className={cn('shrink-0 text-sm font-semibold tabular-nums', PERCENT[t])}>{pct}%</span>
        )}
      </div>

      <Progress
        value={value}
        aria-label={`${window.label}: ${pct}% ${metric}${limited ? ' (limited)' : ''}`}
        className={cn('h-1.5', limited && 'bg-danger-bg')}
        indicatorClassName={FILL[t]}
      />

      {counters && <span className="text-[11px] leading-3.5 text-text-tertiary tabular-nums">{counters}</span>}
    </li>
  )

  return (
    <Tooltip>
      <TooltipTrigger asChild>{row}</TooltipTrigger>
      <TooltipContent>
        <span className="block tabular-nums">
          {usedPct}% used · {leftPct}% left
        </span>
        {counters && <span className="block text-text-secondary tabular-nums">{counters}</span>}
        {at && <span className="block text-text-tertiary">Resets {at}</span>}
      </TooltipContent>
    </Tooltip>
  )
}
