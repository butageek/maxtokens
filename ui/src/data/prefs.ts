// Display preferences for the flyout (layout mode: `detailed` | `compact`,
// quota metric: `left` | `used`), persisted in `localStorage` and synced live
// between the tray flyout and the settings window via the `storage` event.

import { useCallback, useEffect, useState } from 'react'

export type FlyoutMode = 'detailed' | 'compact'
export type QuotaMetric = 'left' | 'used'

export const FLYOUT_MODE_STORAGE_KEY = 'maxtokens:flyout-mode'
export const QUOTA_METRIC_STORAGE_KEY = 'maxtokens:quota-metric'

export function parseFlyoutMode(raw: string | null | undefined): FlyoutMode {
  if (raw === 'compact' || raw === 'detailed') return raw
  return 'detailed'
}

export function parseQuotaMetric(raw: string | null | undefined): QuotaMetric {
  if (raw === 'used' || raw === 'left') return raw
  return 'left'
}

function readStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key)
  } catch {
    return null
  }
}

function writeStorage(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value)
  } catch {
    // Ignore storage quota / privacy errors.
  }
}

export function readFlyoutMode(): FlyoutMode {
  if (typeof window === 'undefined') return 'detailed'
  return parseFlyoutMode(readStorage(FLYOUT_MODE_STORAGE_KEY))
}

export function readQuotaMetric(): QuotaMetric {
  if (typeof window === 'undefined') return 'left'
  return parseQuotaMetric(readStorage(QUOTA_METRIC_STORAGE_KEY))
}

export function useDisplayPrefs(): {
  layout: FlyoutMode
  metric: QuotaMetric
  setLayout: (next: FlyoutMode) => void
  setMetric: (next: QuotaMetric) => void
  toggleMetric: () => void
} {
  const [layout, setLayoutState] = useState<FlyoutMode>(() => readFlyoutMode())
  const [metric, setMetricState] = useState<QuotaMetric>(() => readQuotaMetric())

  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === FLYOUT_MODE_STORAGE_KEY) setLayoutState(parseFlyoutMode(e.newValue))
      if (e.key === QUOTA_METRIC_STORAGE_KEY) setMetricState(parseQuotaMetric(e.newValue))
    }
    window.addEventListener('storage', onStorage)
    return () => window.removeEventListener('storage', onStorage)
  }, [])

  const setLayout = useCallback((next: FlyoutMode) => {
    writeStorage(FLYOUT_MODE_STORAGE_KEY, next)
    setLayoutState(next)
  }, [])

  const setMetric = useCallback((next: QuotaMetric) => {
    writeStorage(QUOTA_METRIC_STORAGE_KEY, next)
    setMetricState(next)
  }, [])

  const toggleMetric = useCallback(() => {
    setMetricState((prev) => {
      const next: QuotaMetric = prev === 'left' ? 'used' : 'left'
      writeStorage(QUOTA_METRIC_STORAGE_KEY, next)
      return next
    })
  }, [])

  return { layout, metric, setLayout, setMetric, toggleMetric }
}
