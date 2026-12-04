// Where the page gets its data: the MaxTokens shell (typed IPC, ipc.ts), or
// — only when built with MAXTOKENS_DEMO=1 — the in-memory demo in demo.ts.
// Outside both (a plain `vite dev`), the page says so; it never invents data.
// `DEMO` is a build-time constant, so a production bundle tree-shakes demo.ts
// away entirely (npm run build && grep -c demo dist/assets/*.js → 0).
// Both windows (data/routes.ts) use the same hook and pick what they show.

import { useEffect, useMemo, useRef, useState } from 'react'
import { demoBackend } from './demo'
import {
  isTauri,
  tauriBackend,
  type Backend,
  type KeysView,
  type Snapshot,
  type TestResult,
  type UpdateView,
} from '../ipc'
import type { ProviderId } from '../types'

export type Mode = 'loading' | 'app' | 'demo' | 'none'

/** True when the bundle was built with demo data (`MAXTOKENS_DEMO=1`). */
export const DEMO = Boolean(import.meta.env.MAXTOKENS_DEMO)

async function loadBackend(): Promise<Backend | null> {
  if (isTauri()) return tauriBackend
  if (DEMO) return demoBackend()
  return null
}

export interface AppActions {
  refresh(): Promise<void>
  setKey(provider: ProviderId, key: string): Promise<void>
  removeKey(provider: ProviderId): Promise<void>
  testKey(provider: ProviderId, key: string): Promise<TestResult>
  checkForUpdates(): Promise<void>
  installUpdate(): Promise<void>
  openReleasesPage(): Promise<void>
  /** Shows the settings window (no-op outside the shell — in a browser tab
   * the settings page is `?view=settings`). */
  openSettings(): Promise<void>
  /** The settings page's first paint: the shell shows its window. */
  settingsReady(): Promise<void>
  /** Syncs the user's theme choice to the native settings window title bar. */
  setTheme(theme: 'system' | 'light' | 'dark'): Promise<void>
  /** The flyout hooks (ipc.ts `Backend`): whether a text field has focus,
   * document blur, content height, Esc. No-ops outside the shell. */
  panelEditing(editing: boolean): Promise<void>
  panelBlur(): Promise<void>
  setPanelHeight(height: number): Promise<void>
  closePanel(): Promise<void>
}

export interface UseAppOptions {
  /** Whether to tick `now` every second while visible (the flyout's countdowns
   * and reading age). Disabled on the settings page, which never reads `now`. */
  tick?: boolean
  /** Whether to fetch and subscribe to usage snapshots. */
  loadUsage?: boolean
}

export interface AppData {
  mode: Mode
  /** Milliseconds, ticking once a second while visible (countdowns and age). */
  now: number
  snapshot: Snapshot | null
  keys: KeysView | null
  keysError: string | null
  update: UpdateView | null
  actions: AppActions
}

/** Connects to the backend once, keeps the readings, keys and updater state
 * current (events), and exposes the commands as promises. */
export function useApp(options: UseAppOptions = {}): AppData {
  const { tick = true, loadUsage = true } = options
  const backend = useRef<Backend | null>(null)
  const [mode, setMode] = useState<Mode>('loading')
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [keys, setKeys] = useState<KeysView | null>(null)
  const [keysError, setKeysError] = useState<string | null>(null)
  const [update, setUpdate] = useState<UpdateView | null>(null)
  const [now, setNow] = useState(() => Date.now())
  // In the tray app the flyout starts hidden; pause the 1 s timer until the
  // shell shows it (in demo mode in a browser tab it is visible right away).
  const [panelVisible, setPanelVisible] = useState(() => !isTauri())

  useEffect(() => {
    let disposed = false
    const unlisten: Array<() => void> = []
    loadBackend().then(async (b) => {
      if (disposed) return
      backend.current = b
      if (!b) {
        setMode('none')
        return
      }
      const [snapRes, keysRes, updateRes] = await Promise.allSettled([
        loadUsage ? b.getUsage() : Promise.resolve(null),
        b.getKeys(),
        b.getUpdateState(),
      ])
      if (disposed) return
      if (snapRes.status === 'fulfilled' && snapRes.value) setSnapshot(snapRes.value)
      if (keysRes.status === 'fulfilled') {
        setKeys(keysRes.value)
        setKeysError(null)
      } else {
        setKeysError(keysRes.reason instanceof Error ? keysRes.reason.message : String(keysRes.reason))
      }
      if (updateRes.status === 'fulfilled') setUpdate(updateRes.value)
      setMode(b.mode)
      if (loadUsage) {
        unlisten.push(
          await b.onUsage((s) => {
            setSnapshot(s)
            if (tick) setNow(Date.now())
          }),
        )
      }
      unlisten.push(await b.onUpdate((v) => setUpdate(v)))
      if (tick && b.mode === 'app') {
        unlisten.push(
          await b.onPanelVisible((visible) => {
            setPanelVisible(visible)
            if (visible) setNow(Date.now())
          }),
        )
      }
    })
    return () => {
      disposed = true
      unlisten.forEach((f) => f())
    }
  }, [tick, loadUsage])

  // Only tick `now` when the page actually needs it and is visible — zero
  // background React renders while the flyout is hidden or on SettingsPage.
  useEffect(() => {
    if (!tick || !panelVisible) return
    let timer: number | null = null
    const start = () => {
      if (timer !== null || document.hidden) return
      setNow(Date.now())
      timer = window.setInterval(() => setNow(Date.now()), 1000)
    }
    const stop = () => {
      if (timer === null) return
      window.clearInterval(timer)
      timer = null
    }
    const onVisibility = () => {
      if (document.hidden) stop()
      else start()
    }
    start()
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      stop()
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [tick, panelVisible])

  // Stable reference across renders so `useFlyoutBridge` and `SettingsPage`
  // effects never tear down and re-run on `now` / state updates.
  const actions = useMemo<AppActions>(() => {
    const b = (): Backend => {
      if (!backend.current) throw new Error('The MaxTokens shell is not connected.')
      return backend.current
    }
    return {
      refresh: async () => {
        const s = await b().refresh()
        setSnapshot(s)
      },
      setKey: async (provider, key) => {
        const next = await b().setKey(provider, key)
        setKeys(next)
        setKeysError(null)
      },
      removeKey: async (provider) => {
        const next = await b().removeKey(provider)
        setKeys(next)
        setKeysError(null)
      },
      testKey: (provider, key) => b().testKey(provider, key),
      checkForUpdates: async () => b().checkForUpdates(),
      installUpdate: async () => b().installUpdate(),
      openReleasesPage: async () => b().openReleasesPage(),
      openSettings: async () => b().openSettings(),
      settingsReady: async () => b().settingsReady(),
      setTheme: async (theme) => b().setTheme(theme),
      panelEditing: async (editing) => b().panelEditing(editing),
      panelBlur: async () => b().panelBlur(),
      setPanelHeight: async (height) => b().setPanelHeight(height),
      closePanel: async () => b().closePanel(),
    }
  }, [])

  return { mode, now, snapshot, keys, keysError, update, actions }
}
