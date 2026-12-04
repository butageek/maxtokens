// Run with `npm test` (Node's built-in runner; TypeScript is stripped natively).
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { compact, countdown, dotStatus, fetchedAgo, isStale, shortError, summarize, tone, updatedPhrase, windowPercent } from './format.ts'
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

function usage(overrides: Partial<Usage> = {}): Usage {
  return { provider: 'zai', name: 'z.ai GLM Coding Plan', interval_secs: 300, windows: [], ...overrides }
}

test('countdown is compact and never negative', () => {
  assert.equal(countdown(null, now), null)
  assert.equal(countdown('garbage', now), null)
  assert.equal(countdown(iso(-5_000), now), 'now')
  assert.equal(countdown(iso(5 * MINUTE), now), '5m')
  assert.equal(countdown(iso(2 * HOUR + 13 * MINUTE + 30_000), now), '2h 13m')
  assert.equal(countdown(iso(4 * DAY + 2 * HOUR), now), '4d 2h')
  assert.equal(countdown(iso(DAY), now), '1d 0h')
})

test('fetchedAgo is coarse and never negative', () => {
  assert.equal(fetchedAgo(null, now), null)
  assert.equal(fetchedAgo(iso(-12_000), now), '12s ago')
  assert.equal(fetchedAgo(iso(-5 * MINUTE), now), '5m ago')
  assert.equal(fetchedAgo(iso(-3 * HOUR - 59_000), now), '3h ago')
  assert.equal(fetchedAgo(iso(30_000), now), '0s ago')
})

test('stale means older than twice the interval; never-fetched is not stale', () => {
  assert.equal(isStale(usage(), now), false)
  assert.equal(isStale(usage({ fetched_at: iso(-599_000) }), now), false)
  assert.equal(isStale(usage({ fetched_at: iso(-600_000) }), now), true)
  assert.equal(isStale(usage({ interval_secs: 60, fetched_at: iso(-600_000) }), now), true)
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
  const full = usage({
    windows: [
      window({ id: 'five-hour', label: '5-hour', remaining_percent: 78.4 }),
      window({ id: 'weekly', label: 'Weekly', remaining_percent: 0, status: 'rate_limited' }),
    ],
  })
  assert.equal(summarize(full), '5-hour 78% left · Weekly LIMITED')
  assert.equal(summarize(usage({ error: 'x' })), 'no reading')
})

test('the status dot follows the reading', () => {
  const fresh = iso(-12_000)
  const good = usage({ fetched_at: fresh, windows: [window({ remaining_percent: 78 })] })
  assert.equal(dotStatus(usage(), now), 'waiting')
  assert.equal(dotStatus(usage({ error: 'x' }), now), 'error', 'never answered: red')
  assert.equal(dotStatus(good, now), 'ok')
  assert.equal(dotStatus(usage({ ...good, error: 'HTTP 503' }), now), 'warn', 'last fetch failed')
  assert.equal(dotStatus(usage({ ...good, fetched_at: iso(-11 * MINUTE) }), now), 'warn', 'stale')
  assert.equal(
    dotStatus(usage({ fetched_at: fresh, windows: [window({ remaining_percent: 25 })] }), now),
    'warn',
    'a window runs low',
  )
  assert.equal(dotStatus(usage({ fetched_at: fresh, windows: [] }), now), 'ok', 'answered, nothing to warn about')
})

test('shortError shrinks URLs to their host and leaves the rest of the message', () => {
  assert.equal(
    shortError('HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream unavailable'),
    'HTTP 503 from opencode.ai: upstream unavailable',
  )
  assert.equal(shortError('zai: the API key was rejected (HTTP 401)'), 'zai: the API key was rejected (HTTP 401)')
  assert.equal(shortError('no key for zai: set ZAI_API_KEY'), 'no key for zai: set ZAI_API_KEY')
  assert.equal(shortError('could not reach https://api.z.ai (see https://example.com/a/b).'), 'could not reach api.z.ai (see example.com).')
})

test('updatedPhrase shows just now under 30s and delegates after', () => {
  assert.equal(updatedPhrase(null, now), null)
  assert.equal(updatedPhrase(iso(-12_000), now), 'just now')
  assert.equal(updatedPhrase(iso(5_000), now), 'just now')
  assert.equal(updatedPhrase(iso(-45_000), now), '45s ago')
  assert.equal(updatedPhrase(iso(-5 * MINUTE), now), '5m ago')
})

test('windowPercent returns remaining or used percent by metric', () => {
  const w = window({ used_percent: 22, remaining_percent: 78 })
  assert.equal(windowPercent(w, 'left'), 78)
  assert.equal(windowPercent(w, 'used'), 22)
})
