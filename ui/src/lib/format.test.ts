// Run with `npm test` (Node's built-in runner; TypeScript is stripped natively).
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { compact, countdown, fetchedAgo, isStale, summarize, tone } from './format.ts'
import type { QuotaWindow, Usage } from '../types.ts'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
const now = Date.UTC(2026, 10, 21, 14, 3)

const iso = (offset: number) => new Date(now + offset).toISOString()

function window(overrides: Partial<QuotaWindow>): QuotaWindow {
  return {
    id: 'five-hour',
    label: '5-hour',
    used_percent: 10,
    remaining_percent: 90,
    resets_at: null,
    scope: 'shared',
    status: 'ok',
    ...overrides,
  }
}

test('countdown uses RelativeTimeFormat for the future', () => {
  // Locale-dependent wording, so assert on the unit and the sign instead of exact text.
  const en = new Intl.RelativeTimeFormat('en', { numeric: 'auto' })
  assert.equal(countdown(null, now), null)
  assert.equal(countdown('garbage', now), null)
  assert.equal(countdown(iso(-5_000), now), 'now')
  assert.equal(countdown(iso(5 * MINUTE), now), en.format(5, 'minute'))
  assert.equal(countdown(iso(2 * HOUR + 13 * MINUTE), now), en.format(2, 'hour'))
  assert.equal(countdown(iso(4 * DAY + 2 * HOUR), now), en.format(4, 'day'))
})

test('countdown reads naturally in English', () => {
  assert.equal(countdown(iso(2 * HOUR), now), 'in 2 hours')
  assert.equal(countdown(iso(DAY + HOUR), now), 'tomorrow')
})

test('fetchedAgo is coarse and never negative', () => {
  assert.equal(fetchedAgo(null, now), null)
  assert.equal(fetchedAgo(iso(-12_000), now), '12s ago')
  assert.equal(fetchedAgo(iso(-5 * MINUTE), now), '5m ago')
  assert.equal(fetchedAgo(iso(-3 * HOUR - 59_000), now), '3h ago')
  assert.equal(fetchedAgo(iso(30_000), now), '0s ago')
})

test('stale means older than twice the interval; never-fetched is not stale', () => {
  const usage = { provider: 'zai', name: 'z.ai', interval_secs: 300, windows: [] } as Usage
  assert.equal(isStale(usage, now), false)
  assert.equal(isStale({ ...usage, fetched_at: iso(-599_000) }, now), false)
  assert.equal(isStale({ ...usage, fetched_at: iso(-600_000) }, now), true)
  assert.equal(isStale({ ...usage, interval_secs: 60, fetched_at: iso(-600_000) }, now), true)
})

test('tone, compact and summarize', () => {
  assert.equal(tone(window({ remaining_percent: 50 })), 'ok')
  assert.equal(tone(window({ remaining_percent: 20 })), 'warn')
  assert.equal(tone(window({ remaining_percent: 5 })), 'danger')
  assert.equal(tone(window({ remaining_percent: 80, status: 'rate_limited' })), 'danger')
  assert.equal(compact(950), '950')
  assert.equal(compact(1_828), '1.8k')
  assert.equal(compact(12_000), '12k')
  assert.equal(compact(2_500_000), '2.5M')
  const usage: Usage = {
    provider: 'zai',
    name: 'z.ai',
    interval_secs: 300,
    windows: [window({ id: 'five-hour', label: '5-hour', remaining_percent: 78.4 }), window({ id: 'weekly', label: 'Weekly', remaining_percent: 0, status: 'rate_limited' })],
  }
  assert.equal(summarize(usage), '5-hour 78% left · Weekly LIMITED')
  assert.equal(summarize({ ...usage, windows: [], error: 'x' }), 'no reading')
})
