// The typed other end of src-tauri/src/commands.rs: command names, argument
// and payload shapes (serde JSON, snake_case field names) and the two events
// the shell emits. Keep in sync with the Rust side; `demo.ts` implements the
// same `Backend` for plain `vite dev`.

import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { QuotaWindow, ProviderId, Usage } from './types'

/** What the window renders: every reading plus why nothing could be polled. */
export interface Snapshot {
  usage: Usage[]
  startup_error: string | null
}

/** One provider's key configuration as the settings view shows it — never the key. */
export interface KeyInfo {
  provider: ProviderId
  name: string
  /** Environment variable that would override a saved key: `ZAI_API_KEY`. */
  key_var: string
  /** Where to get a key: "z.ai console → API keys (international site)". */
  hint: string
  /** The environment variable is set: it wins over any saved key. */
  from_env: boolean
  /** A key is saved in the credential store. */
  stored: boolean
}

export interface KeysView {
  /** Where saved keys live: "Windows Credential Manager". */
  store: string
  keys: KeyInfo[]
}

/** The outcome of one request with a key (`test_key`): a reading. */
export interface TestResult {
  windows: QuotaWindow[]
  /** "5-hour 78% left · Weekly 75% left" when the key works. */
  summary: string | null
  /** Why it did not, in the provider's words. */
  error: string | null
  plan: string | null
}

export type UpdateState =
  | 'unknown'
  | 'checking'
  | 'up_to_date'
  | 'available'
  | 'failed'
  | 'installing'
  | 'install_failed'

/** The updater as the settings view shows it (src-tauri `update::UpdateView`). */
export interface UpdateView {
  state: UpdateState
  version: string | null
  current: string
  status: string | null
  /** `[label, enabled]` of the install button; null when there is nothing to install. */
  install: [string, boolean] | null
}

/** Everything the page asks of the shell. */
export interface Backend {
  mode: 'app' | 'demo'
  getUsage(): Promise<Snapshot>
  /** Poll every provider now; resolves with the readings as they are. */
  refresh(): Promise<Snapshot>
  getKeys(): Promise<KeysView>
  setKey(provider: ProviderId, key: string): Promise<KeysView>
  removeKey(provider: ProviderId): Promise<KeysView>
  testKey(provider: ProviderId, key: string): Promise<TestResult>
  openReleasesPage(): Promise<void>
  checkForUpdates(): Promise<void>
  getUpdateState(): Promise<UpdateView>
  installUpdate(): Promise<void>
  /** Shows the settings window — from the flyout's gear or the empty
   * state's button (the shell creates it on first use). */
  openSettings(): Promise<void>
  /** The settings page has painted: the shell shows the window it built
   * hidden, so the first frame is never a white flash in dark mode. */
  settingsReady(): Promise<void>
  /** Syncs the user's chosen theme (`system` | `light` | `dark`) to the
   * native settings window chrome (title bar). */
  setTheme(theme: 'system' | 'light' | 'dark'): Promise<void>
  /** Calls `cb` whenever the readings change; resolves to the unlistener. */
  onUsage(cb: (snapshot: Snapshot) => void): Promise<UnlistenFn>
  onUpdate(cb: (view: UpdateView) => void): Promise<UnlistenFn>
  /** Calls `cb` when the flyout window is shown or hidden by the shell. */
  onPanelVisible(cb: (visible: boolean) => void): Promise<UnlistenFn>
  /** The flyout's side of the shell (src-tauri `app.rs`): the page reports
   * whether a text field has focus (the shell keeps an unfocused flyout up
   * for it), when the webview document blurs, how tall it laid out, and hands
   * Esc over. Where the pointer is, the shell's watchdog reads for itself. */
  panelEditing(editing: boolean): Promise<void>
  /** WebView2 `window.blur`: close immediately if the flyout lost foreground. */
  panelBlur(): Promise<void>
  /** The page's content is `height` CSS px tall: the flyout is sized to fit. */
  setPanelHeight(height: number): Promise<void>
  /** Esc: close the flyout. */
  closePanel(): Promise<void>
}

/** Event names (src-tauri `app.rs`). */
export const USAGE_EVENT = 'maxtokens:usage'
export const UPDATE_EVENT = 'maxtokens:update'
export const PANEL_VISIBLE_EVENT = 'maxtokens:panel-visible'

/** Running inside the MaxTokens shell (WebView2): typed `invoke`s and `listen`s. */
export const tauriBackend: Backend = {
  mode: 'app',
  getUsage: () => invoke<Snapshot>('get_usage'),
  refresh: () => invoke<Snapshot>('refresh'),
  getKeys: () => invoke<KeysView>('get_keys'),
  setKey: (provider, key) => invoke<KeysView>('set_key', { provider, key }),
  removeKey: (provider) => invoke<KeysView>('remove_key', { provider }),
  testKey: (provider, key) => invoke<TestResult>('test_key', { provider, key }),
  openReleasesPage: () => invoke<void>('open_releases_page'),
  checkForUpdates: () => invoke<void>('check_for_updates'),
  getUpdateState: () => invoke<UpdateView>('get_update_state'),
  installUpdate: () => invoke<void>('install_update'),
  openSettings: () => invoke<void>('open_settings'),
  settingsReady: () => invoke<void>('settings_ready'),
  setTheme: (theme) => invoke<void>('set_theme', { theme }),
  onUsage: (cb) => listen<Snapshot>(USAGE_EVENT, (event) => cb(event.payload)),
  onUpdate: (cb) => listen<UpdateView>(UPDATE_EVENT, (event) => cb(event.payload)),
  onPanelVisible: (cb) => listen<boolean>(PANEL_VISIBLE_EVENT, (event) => cb(event.payload)),
  panelEditing: (editing) => invoke<void>('panel_editing', { editing }),
  panelBlur: () => invoke<void>('panel_blur'),
  setPanelHeight: (height) => invoke<void>('set_panel_height', { height }),
  closePanel: () => invoke<void>('close_panel'),
}

export { isTauri }
