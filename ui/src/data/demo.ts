// Demo data for plain `vite dev`, built in only when the MAXTOKENS_DEMO
// environment variable is set (`MAXTOKENS_DEMO=1 npm run dev` in ui/, see
// vite.config.ts) — the production bundle never ships it. Deterministic
// shapes: two providers, every window kind, one stale with an error. The
// settings page works against an in-memory "store": `testKey` accepts keys
// starting with `good` and rejects the rest.
//
// The window is the route (routes.ts): `/?view=settings` lays the settings
// page out, anything else the flyout. Variants through the URL hash,
// comma-separated (hash.ts `hashFlags`): `empty` (no providers), `env`
// (opencode-go's key comes from the environment), `update` (an update is
// available), `failed` (the last install did not complete) — e.g.
// `/?view=settings#update,env`.

import type { Backend, KeysView, TestResult, UpdateView } from '../ipc'
import type { ProviderId, Usage } from '../types'
import { hashFlags } from './hash'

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
        { id: 'five-hour', label: '5-hour', used_percent: 22, remaining_percent: 78, resets_at: minutes(133), scope: 'shared', status: 'ok' },
        { id: 'weekly', label: 'Weekly', used_percent: 25, remaining_percent: 75, resets_at: days(4.1), scope: 'shared', status: 'ok' },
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
        { id: 'rolling', label: '5-hour', used_percent: 30, remaining_percent: 70, resets_at: minutes(65), scope: 'shared', status: 'ok' },
        { id: 'weekly', label: 'Weekly', used_percent: 100, remaining_percent: 0, resets_at: days(2), scope: 'shared', status: 'rate_limited' },
        { id: 'monthly', label: 'Monthly', used_percent: 50, remaining_percent: 50, resets_at: days(20.5), scope: 'shared', status: 'ok' },
      ],
      error: 'HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream unavailable',
    },
  ]
}

const NAMES: Record<ProviderId, string> = {
  zai: 'z.ai GLM Coding Plan',
  'opencode-go': 'OpenCode Go',
}

const CURRENT = '0.6.0'
const NEXT = '0.6.1'

export function demoBackend(): Backend {
  const flags = hashFlags()
  const empty = flags.has('empty')
  const env = flags.has('env')
  const stored = new Map<ProviderId, string>(empty ? [] : [['zai', 'demo'], ['opencode-go', 'demo']])
  const usage = () => (empty ? [] : mockUsage())

  const keysView = (): KeysView => ({
    store: 'demo credential store',
    keys: (['opencode-go', 'zai'] as ProviderId[]).map((id) => ({
      provider: id,
      name: NAMES[id],
      key_var: id === 'zai' ? 'ZAI_API_KEY' : 'OPENCODE_GO_API_KEY',
      hint: id === 'zai' ? 'z.ai console → API keys (international site)' : 'OpenCode Console → API keys (the same key you use for Go)',
      from_env: env && id === 'opencode-go',
      stored: stored.has(id),
    })),
  })

  const updateView = (): UpdateView => {
    if (flags.has('update')) {
      return { state: 'available', version: NEXT, current: CURRENT, status: `v${NEXT} available (running v${CURRENT})`, install: [`Install update v${NEXT}`, true] }
    }
    if (flags.has('failed')) {
      return {
        state: 'install_failed',
        version: NEXT,
        current: CURRENT,
        status: 'Update did not complete — see update.log in %LOCALAPPDATA%\\MaxTokens',
        install: [`Install update v${NEXT}`, true],
      }
    }
    return { state: 'up_to_date', version: null, current: CURRENT, status: `Up to date (v${CURRENT})`, install: null }
  }

  return {
    mode: 'demo',
    getUsage: async () => ({ usage: usage(), startup_error: null }),
    refresh: async () => ({ usage: usage(), startup_error: null }),
    getKeys: async () => keysView(),
    setKey: async (provider, key) => {
      stored.set(provider, key)
      return keysView()
    },
    removeKey: async (provider) => {
      stored.delete(provider)
      return keysView()
    },
    testKey: async (provider, key): Promise<TestResult> => {
      await new Promise((r) => setTimeout(r, 400))
      const reading = usage().find((u) => u.provider === provider)
      if (key.startsWith('good') && reading) {
        return { windows: reading.windows, summary: reading.windows.map((w) => `${w.label} ${Math.round(w.remaining_percent)}% left`).join(' · '), error: null, plan: reading.plan ?? null }
      }
      return {
        windows: [],
        summary: null,
        error: `${provider}: the API key was rejected (HTTP 401). Check the key: the ${provider === 'zai' ? 'ZAI_API_KEY' : 'OPENCODE_GO_API_KEY'} environment variable, or the key saved in the MaxTokens app.`,
        plan: null,
      }
    },
    openReleasesPage: async () => {},
    checkForUpdates: async () => {},
    getUpdateState: async () => updateView(),
    installUpdate: async () => {},
    // A browser tab is no shell: these only matter inside the app.
    openSettings: async () => {},
    settingsReady: async () => {},
    setTheme: async () => {},
    onUsage: async (cb) => {
      const timer = setInterval(() => cb({ usage: usage(), startup_error: null }), 30_000)
      return () => clearInterval(timer)
    },
    onUpdate: async () => () => {},
    onPanelVisible: async () => () => {},
    // A browser tab is no flyout: the shell-side hooks are no-ops here.
    panelEditing: async () => {},
    panelBlur: async () => {},
    setPanelHeight: async () => {},
    closePanel: async () => {},
  }
}
