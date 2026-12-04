// Theme preference (`system` | `light` | `dark`), persisted in `localStorage`
// and synced live across both MaxTokens windows (flyout + settings) via the
// standard browser `storage` event (both windows share the same origin).
//
// `initTheme()` runs in `main.tsx` before React mounts, setting both
// `data-theme` (preference) and `data-resolved-theme` (`light` | `dark`) on
// `<html>` so neither window ever flashes the wrong theme.

import { useCallback, useEffect, useState } from 'react'

export type ThemePreference = 'system' | 'light' | 'dark'
export type ResolvedTheme = 'light' | 'dark'

export const THEME_STORAGE_KEY = 'maxtokens:theme'

const DARK_MEDIA = '(prefers-color-scheme: dark)'

export function parseThemePreference(raw: string | null | undefined): ThemePreference {
  if (raw === 'light' || raw === 'dark' || raw === 'system') return raw
  return 'system'
}

export function resolveTheme(pref: ThemePreference, systemDark: boolean): ResolvedTheme {
  if (pref === 'light' || pref === 'dark') return pref
  return systemDark ? 'dark' : 'light'
}

function systemPrefersDark(): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(DARK_MEDIA).matches
}

export function readThemePreference(): ThemePreference {
  try {
    return parseThemePreference(window.localStorage.getItem(THEME_STORAGE_KEY))
  } catch {
    return 'system'
  }
}

export function applyTheme(pref: ThemePreference): ResolvedTheme {
  const resolved = resolveTheme(pref, systemPrefersDark())
  const root = document.documentElement
  root.dataset.theme = pref
  root.dataset.resolvedTheme = resolved
  root.style.colorScheme = resolved
  return resolved
}

/** Call once at boot (`main.tsx`) before React renders, and keep the document
 * synced if the OS theme or the other window's preference changes. */
export function initTheme(): ThemePreference {
  const pref = readThemePreference()
  applyTheme(pref)
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    const mq = window.matchMedia(DARK_MEDIA)
    const onMedia = () => {
      if (readThemePreference() === 'system') applyTheme('system')
    }
    mq.addEventListener?.('change', onMedia)
  }
  if (typeof window !== 'undefined') {
    window.addEventListener('storage', (e) => {
      if (e.key === THEME_STORAGE_KEY) applyTheme(parseThemePreference(e.newValue))
    })
  }
  return pref
}

/** Reactive theme preference + setter for the Settings Appearance page. */
export function useTheme(onChange?: (pref: ThemePreference) => void): {
  preference: ThemePreference
  resolved: ResolvedTheme
  setPreference: (next: ThemePreference) => void
} {
  const [preference, setPrefState] = useState<ThemePreference>(() => readThemePreference())
  const [resolved, setResolved] = useState<ResolvedTheme>(() => resolveTheme(readThemePreference(), systemPrefersDark()))

  useEffect(() => {
    const sync = () => {
      const current = readThemePreference()
      setPrefState(current)
      setResolved(applyTheme(current))
    }
    const mq = window.matchMedia?.(DARK_MEDIA)
    const onStorage = (e: StorageEvent) => {
      if (e.key === THEME_STORAGE_KEY) sync()
    }
    mq?.addEventListener?.('change', sync)
    window.addEventListener('storage', onStorage)
    return () => {
      mq?.removeEventListener?.('change', sync)
      window.removeEventListener('storage', onStorage)
    }
  }, [])

  const setPreference = useCallback(
    (next: ThemePreference) => {
      try {
        window.localStorage.setItem(THEME_STORAGE_KEY, next)
      } catch {
        // Ignore storage quota / privacy errors.
      }
      setPrefState(next)
      setResolved(applyTheme(next))
      onChange?.(next)
    },
    [onChange],
  )

  return { preference, resolved, setPreference }
}
