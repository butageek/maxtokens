// Pure formatting helpers for the panel.

import type { QuotaWindow, Usage } from '../types'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
// The compact countdown works in whole seconds.
const DAY_SECS = DAY / 1000
const HOUR_SECS = HOUR / 1000

/** `2h 13m`, `4d 2h`, `5m`, `now` until a reset — or null when there is no reset time. */
export function countdown(resetsAt: string | null | undefined, now: number): string | null {
  if (!resetsAt) return null
  const at = Date.parse(resetsAt)
  if (Number.isNaN(at)) return null
  const secs = Math.round((at - now) / 1000)
  if (secs <= 0) return 'now'
  const days = Math.floor(secs / DAY_SECS)
  const hours = Math.floor((secs % DAY_SECS) / HOUR_SECS)
  const minutes = Math.floor((secs % HOUR_SECS) / 60)
  if (days > 0) return `${days}d ${hours}h`
  if (hours > 0) return `${hours}h ${minutes}m`
  return `${minutes}m`
}

/** "12s ago", "5m ago" — or null when never fetched. */
export function fetchedAgo(fetchedAt: string | null | undefined, now: number): string | null {
  if (!fetchedAt) return null
  const at = Date.parse(fetchedAt)
  if (Number.isNaN(at)) return null
  const secs = Math.max(0, Math.round((now - at) / 1000))
  if (secs < 60) return `${secs}s ago`
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`
  if (secs < 86400) return `${Math.floor(secs / 3600)}h ago`
  return `${Math.floor(secs / 86400)}d ago`
}

/** Stale once the reading is older than twice its interval (never when unset). */
export function isStale(usage: Usage, now: number): boolean {
  if (!usage.fetched_at) return false
  const at = Date.parse(usage.fetched_at)
  if (Number.isNaN(at)) return false
  return now - at >= 2 * usage.interval_secs * 1000
}

export function isLimited(window: QuotaWindow): boolean {
  return window.status === 'rate_limited' || window.remaining_percent <= 0
}

/** Colour bucket for a bar: plenty left / getting low / nearly out. */
export function tone(window: QuotaWindow): 'ok' | 'warn' | 'danger' {
  if (isLimited(window) || window.remaining_percent < 10) return 'danger'
  if (window.remaining_percent < 30) return 'warn'
  return 'ok'
}

export type DotStatus = 'ok' | 'warn' | 'error' | 'waiting'

/** The header's status dot for a provider: red when it never answered,
 * grey while it has not yet, amber when the latest fetch failed or the
 * reading is stale or a window runs low, green otherwise. */
export function dotStatus(usage: Usage, now: number): DotStatus {
  if (!usage.fetched_at) return usage.error ? 'error' : 'waiting'
  if (usage.error || isStale(usage, now)) return 'warn'
  if (usage.windows.some((w) => tone(w) !== 'ok')) return 'warn'
  return 'ok'
}

/** The dot in words (tooltips). */
export const DOT_LABEL: Record<DotStatus, string> = {
  ok: 'up to date',
  warn: 'attention',
  error: 'error',
  waiting: 'waiting',
}

/** "12.0k / 20k credits", "1.8k / 4k calls" */
export function amount(w: QuotaWindow): string | null {
  if (!w.amount) return null
  return `${compact(w.amount.used)} / ${compact(w.amount.total)} ${w.amount.unit}`
}

export function compact(n: number): string {
  if (n >= 1_000_000) return `${trim(n / 1_000_000)}M`
  if (n >= 10_000) return `${trim(n / 1_000)}k`
  if (n >= 1_000) return `${trim(n / 1_000)}k`
  return String(Math.round(n))
}

function trim(n: number): string {
  return n.toFixed(n < 10 ? 1 : 0).replace(/\.0$/, '')
}

/** The worst window of a provider — the one to put in a tooltip. */
export function tightest(usage: Usage): QuotaWindow | null {
  return usage.windows.reduce<QuotaWindow | null>(
    (worst, w) => (!worst || w.remaining_percent < worst.remaining_percent ? w : worst),
    null,
  )
}

/** "5-hour 78% left · Weekly LIMITED · MCP monthly 55%" (matches usage_core::summarize). */
export function summarize(usage: Usage): string {
  if (usage.windows.length === 0) return usage.error ? 'no reading' : 'no data'
  return usage.windows
    .map((w) => (isLimited(w) ? `${w.label} LIMITED` : `${w.label} ${Math.round(w.remaining_percent)}% left`))
    .join(' · ')
}

/** An error message for the flyout's one-liner: any URL shrinks to its host
 * ("HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream
 * unavailable" → "HTTP 503 from opencode.ai: upstream unavailable") — the
 * path is noise at 340 px; the full text stays a tooltip away. */
export function shortError(text: string): string {
  return text.replace(/https?:\/\/[^\s/,;:()[\]{}]+(?:\/[^\s,;:()[\]{}]*)*/g, (url) => new URL(url).host)
}

const CLOCK_FORMAT = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
})

/** Local time "Nov 21, 14:05" for a reset stamp's tooltip. */
export function clock(iso: string | null | undefined): string | null {
  if (!iso) return null
  const at = Date.parse(iso)
  if (Number.isNaN(at)) return null
  return CLOCK_FORMAT.format(at)
}

/** Human-friendly age for detail headers: "just now" under 30 s, else `fetchedAgo`. */
export function updatedPhrase(fetchedAt: string | null | undefined, now: number): string | null {
  if (!fetchedAt) return null
  const at = Date.parse(fetchedAt)
  if (Number.isNaN(at)) return null
  const secs = Math.max(0, Math.round((now - at) / 1000))
  if (secs < 30) return 'just now'
  return fetchedAgo(fetchedAt, now)
}

/** Percentage value for a quota window according to the chosen metric (`left` or `used`). */
export function windowPercent(window: QuotaWindow, metric: 'left' | 'used'): number {
  return metric === 'used' ? window.used_percent : window.remaining_percent
}
