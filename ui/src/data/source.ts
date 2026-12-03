// Where the page gets its data: the MaxTokens shell (typed IPC, ipc.ts), or
// — only when built with MAXTOKENS_DEMO=1 — the in-memory demo in demo.ts.
// Outside both (a plain `vite dev`), the page says so; it never invents data.
// `DEMO` is a build-time constant, so a production bundle tree-shakes demo.ts
// away entirely (npm run build && grep -c demo dist/assets/*.js → 0).
// Both windows (data/routes.ts) use the same hook and pick what they show.

import { useEffect, useRef, useState } from 'react'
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
  /** The flyout hooks (ipc.ts `Backend`): whether a text field has focus,
   * content height, Esc. No-ops outside the shell. */
  panelEditing(editing: boolean): Promise<void>
  setPanelHeight(height: number): Promise<void>
  closePanel(): Promise<void>
}

export interface AppData {
  mode: Mode
  /** Milliseconds, ticking once a second (countdowns and age). */
  now: number
  snapshot: Snapshot | null
  keys: KeysView | null
  update: UpdateView | null
  actions: AppActions
}

/** Connects to the backend once, keeps the readings, keys and updater state
 * current (events), and exposes the commands as promises. */
export function useApp(): AppData {
  const backend = useRef<Backend | null>(null)
  const [mode, setMode] = useState<Mode>('loading')
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [keys, setKeys] = useState<KeysView | null>(null)
  const [update, setUpdate] = useState<UpdateView | null>(null)
  const [now, setNow] = useState(() => Date.now())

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
      const [snap, k, u] = await Promise.all([b.getUsage(), b.getKeys(), b.getUpdateState()])
      if (disposed) return
      setSnapshot(snap)
      setKeys(k)
      setUpdate(u)
      setMode(b.mode)
      unlisten.push(
        await b.onUsage((s) => setSnapshot(s)),
        await b.onUpdate((v) => setUpdate(v)),
      )
    })
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => {
      disposed = true
      unlisten.forEach((f) => f())
      window.clearInterval(timer)
    }
  }, [])

  const b = (): Backend => {
    if (!backend.current) throw new Error('The MaxTokens shell is not connected.')
    return backend.current
  }

  const actions: AppActions = {
    refresh: async () => {
      const s = await b().refresh()
      setSnapshot(s)
    },
    setKey: async (provider, key) => setKeys(await b().setKey(provider, key)),
    removeKey: async (provider) => setKeys(await b().removeKey(provider)),
    testKey: (provider, key) => b().testKey(provider, key),
    checkForUpdates: async () => b().checkForUpdates(),
    installUpdate: async () => b().installUpdate(),
    openReleasesPage: async () => b().openReleasesPage(),
    openSettings: async () => b().openSettings(),
    settingsReady: async () => b().settingsReady(),
    panelEditing: async (editing) => b().panelEditing(editing),
    setPanelHeight: async (height) => b().setPanelHeight(height),
    closePanel: async () => b().closePanel(),
  }

  return { mode, now, snapshot, keys, update, actions }
}
