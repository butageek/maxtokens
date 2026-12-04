// The settings window (routes.ts: `?view=settings`) — Notion-style two-pane
// settings layout: warm stone navigation sidebar (`Providers`, `Appearance`,
// `About`) paired with a flat crisp paper content pane and synced preferences.

import { useCallback, useEffect, useRef, useState } from 'react'

import { About } from './About'
import { Appearance } from './Appearance'
import { Providers } from './Providers'
import { NotInApp } from '@/components/flyout/NotInApp'
import { BrandMark } from '@/components/fluent/brand-mark'
import { Color16Regular, Info16Regular, PlugConnected16Regular } from '@/components/fluent/icons'
import { MessageBar } from '@/components/fluent/message-bar'
import { useDisplayPrefs } from '@/data/prefs'
import { useApp } from '@/data/source'
import { useTheme, type ThemePreference } from '@/data/theme'
import { cn } from '@/lib/utils'

type Section = 'providers' | 'appearance' | 'about'

const NAV: Array<{ id: Section; label: string; icon: typeof PlugConnected16Regular }> = [
  { id: 'providers', label: 'Providers', icon: PlugConnected16Regular },
  { id: 'appearance', label: 'Appearance', icon: Color16Regular },
  { id: 'about', label: 'About', icon: Info16Regular },
]

export function SettingsPage() {
  const app = useApp({ tick: false, loadUsage: false })
  const { mode, actions } = app
  const [section, setSection] = useState<Section>('providers')
  const sentReady = useRef(false)

  const syncNativeTheme = useCallback(
    (pref: ThemePreference) => {
      if (mode === 'app') void actions.setTheme(pref).catch(() => {})
    },
    [mode, actions],
  )
  const theme = useTheme(syncNativeTheme)
  const prefs = useDisplayPrefs()

  // Reveal the hidden window once initial state is ready, and sync the stored
  // theme preference to the native Windows title bar.
  useEffect(() => {
    if (mode !== 'app') return
    void actions.setTheme(theme.preference).catch(() => {})
    if (sentReady.current) return
    sentReady.current = true
    void actions.settingsReady().catch(() => {})
  }, [mode, actions, theme.preference])

  if (mode === 'none') {
    return (
      <main className="flex h-full items-center justify-center bg-surface p-6">
        <NotInApp />
      </main>
    )
  }

  const updatePending = app.update?.state === 'available' || app.update?.state === 'install_failed'

  return (
    <div className="flex h-full bg-surface text-text-primary select-none">
      {/* Left Notion-style sidebar */}
      <aside className="flex w-48 shrink-0 flex-col border-r border-stroke bg-shell px-2.5 py-3.5" aria-label="Settings sections">
        <div className="flex items-center gap-2 px-2 pb-3">
          <BrandMark variant="glyph" className="size-4.5" />
          <span className="truncate text-sm font-semibold tracking-[-0.01em] text-text-primary">MaxTokens</span>
        </div>

        <p className="px-2 pb-1 text-[11px] font-medium text-text-tertiary">Settings</p>
        <nav className="flex flex-col gap-0.5">
          {NAV.map((item) => {
            const Icon = item.icon
            const active = section === item.id
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? 'page' : undefined}
                onClick={() => setSection(item.id)}
                className={cn(
                  'flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sm transition-colors duration-100',
                  active
                    ? 'bg-subtle-hover font-medium text-text-primary'
                    : 'font-normal text-text-secondary hover:bg-subtle-hover hover:text-text-primary',
                )}
              >
                <Icon className={cn('size-4 shrink-0', active ? 'text-text-primary' : 'text-text-secondary')} />
                <span className="truncate">{item.label}</span>
                {item.id === 'about' && updatePending && (
                  <span
                    aria-label="Update available"
                    className={cn(
                      'ml-auto size-1.5 rounded-full',
                      app.update?.state === 'install_failed' ? 'bg-danger' : 'bg-primary',
                    )}
                  />
                )}
              </button>
            )
          })}
        </nav>

        <div className="mt-auto border-t border-stroke px-2 pt-3">
          <span className="text-[11px] text-text-tertiary tabular-nums">Version {app.update?.current ?? '…'}</span>
        </div>
      </aside>

      {/* Main flat Notion content area */}
      <main className="flex-1 overflow-y-auto bg-surface px-8 py-6">
        <div className="mx-auto flex w-full max-w-lg flex-col">
          {app.keysError && section === 'providers' && (
            <MessageBar intent="danger" className="mb-4">
              {app.keysError}
            </MessageBar>
          )}
          {section === 'providers' && app.keys && <Providers keys={app.keys} actions={actions} />}
          {section === 'appearance' && (
            <Appearance
              preference={theme.preference}
              resolved={theme.resolved}
              onSelect={theme.setPreference}
              layout={prefs.layout}
              metric={prefs.metric}
              onLayoutChange={prefs.setLayout}
              onMetricChange={prefs.setMetric}
            />
          )}
          {section === 'about' && <About update={app.update} actions={actions} />}
        </div>
      </main>
    </div>
  )
}
