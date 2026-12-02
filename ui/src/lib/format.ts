// Pure formatting helpers for the panel.

import type { QuotaWindow, Usage } from '../types'

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' })

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

/** "in 2 hours", "in 3 days", "now" — or null when there is no reset time. */
export function countdown(resetsAt: string | null | undefined, now: number): string | null {
  if (!resetsAt) return null
  const at = Date.parse(resetsAt)
  if (Number.isNaN(at)) return null
  const remaining = at - now
  if (remaining <= 0) return 'now'
  const minutes = Math.round(remaining / MINUTE)
  // Positive values are the future in Intl.RelativeTimeFormat ("in 2 hours").
  if (minutes < 60) return rtf.format(minutes, 'minute')
  const hours = Math.round(remaining / HOUR)
  if (hours < 24) return rtf.format(hours, 'hour')
  const days = Math.round(remaining / DAY)
  if (days < 60) return rtf.format(days, 'day')
  return rtf.format(Math.round(days / 30), 'month')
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

/** The worst window of a provider — the one to put in the tray tooltip. */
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

/** Local time "14:05" for a reset stamp's tooltip. */
export function clock(iso: string | null | undefined): string | null {
  if (!iso) return null
  const at = Date.parse(iso)
  if (Number.isNaN(at)) return null
  return new Date(at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
}
