// Where the panel gets its data.
//
// The tray app (src-tauri) injects readings by evaluating
// `window.__MAXTOKENS__ = <Usage[]>` and dispatching `maxtokens:usage` on
// `window` after every refresh. Until that injection lands (plain `vite dev`,
// storybook, tests) we render a mock with the same shape. The hook polls the
// global once a second too, so a bare assignment without the event is picked up.

import { useEffect, useState } from 'react'
import type { Usage } from '../types'

export const USAGE_EVENT = 'maxtokens:usage'

declare global {
  interface Window {
    /** Injected by the Rust host: the latest `Usage[]`. */
    __MAXTOKENS__?: Usage[]
  }
}

/** The injected readings, or null when the host has not provided any. */
export function injected(): Usage[] | null {
  const value = window.__MAXTOKENS__
  return Array.isArray(value) ? value : null
}

export function subscribe(callback: () => void): () => void {
  window.addEventListener(USAGE_EVENT, callback)
  return () => window.removeEventListener(USAGE_EVENT, callback)
}

/** Deterministic mock for development: two providers, every window kind. */
export function mockUsage(now: number = Date.now()): Usage[] {
  const minutes = (n: number) => new Date(now + n * 60_000).toISOString()
  const days = (n: number) => new Date(now + n * 86_400_000).toISOString()
  return [
    {
      provider: 'zai',
      name: 'z.ai GLM Coding Plan',
      plan: 'Pro',
      interval_secs: 300,
      fetched_at: new Date(now - 12_000).toISOString(),
      windows: [
        {
          id: 'five-hour',
          label: '5-hour',
          used_percent: 22,
          remaining_percent: 78,
          resets_at: minutes(133),
          scope: 'shared',
          status: 'ok',
        },
        {
          id: 'weekly',
          label: 'Weekly',
          used_percent: 25,
          remaining_percent: 75,
          resets_at: days(4.1),
          scope: 'shared',
          status: 'ok',
        },
        {
          id: 'mcp',
          label: 'MCP monthly',
          used_percent: 45,
          remaining_percent: 55,
          resets_at: null,
          scope: 'tools',
          status: 'ok',
          amount: { used: 1828, total: 4000, unit: 'calls' },
        },
      ],
    },
    {
      provider: 'opencode-go',
      name: 'OpenCode Go',
      interval_secs: 300,
      // Fetched 11 minutes ago on a 5-minute interval → stale.
      fetched_at: new Date(now - 660_000).toISOString(),
      windows: [
        {
          id: 'rolling',
          label: '5-hour',
          used_percent: 30,
          remaining_percent: 70,
          resets_at: minutes(65),
          scope: 'shared',
          status: 'ok',
        },
        {
          id: 'weekly',
          label: 'Weekly',
          used_percent: 100,
          remaining_percent: 0,
          resets_at: days(2),
          scope: 'shared',
          status: 'rate_limited',
        },
        {
          id: 'monthly',
          label: 'Monthly',
          used_percent: 50,
          remaining_percent: 50,
          resets_at: days(20.5),
          scope: 'shared',
          status: 'ok',
        },
      ],
      error: 'HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream unavailable',
    },
    {
      provider: 'zai-cn',
      name: 'GLM Coding Plan (China)',
      interval_secs: 300,
      fetched_at: null,
      windows: [],
      error: 'zai-cn: no API key set. Set the ZAI_CN_API_KEY environment variable (open.bigmodel.cn console → API keys) — on Windows: setx ZAI_CN_API_KEY <key>, then open a new terminal.',
    },
  ]
}

/** Readings plus a `now` that ticks every second (for countdowns and age). */
export function useUsage(): { usage: Usage[]; now: number; source: 'injected' | 'mock' } {
  const [usage, setUsage] = useState<Usage[] | null>(() => injected())
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    const refresh = () => setUsage(injected())
    const unsubscribe = subscribe(refresh)
    const timer = window.setInterval(() => {
      refresh()
      setNow(Date.now())
    }, 1000)
    return () => {
      unsubscribe()
      window.clearInterval(timer)
    }
  }, [])

  return usage
    ? { usage, now, source: 'injected' }
    : { usage: mockUsage(now), now, source: 'mock' }
}
