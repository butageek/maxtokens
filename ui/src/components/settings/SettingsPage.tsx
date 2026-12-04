// The settings window (routes.ts: `?view=settings`) — Design 1 Windows 11
// Settings layout with a left navigation rail (`Providers`, `Appearance`,
// `About`), elevated Fluent 2 Mica cards, and Light/Dark/System theme sync.

import { useCallback, useEffect, useRef, useState } from 'react'

import { About } from './About'
import { Appearance } from './Appearance'
import { Providers } from './Providers'
import { NotInApp } from '@/components/flyout/NotInApp'
import { BrandMark } from '@/components/fluent/brand-mark'
import { Color16Regular, Info16Regular, PlugConnected16Regular } from '@/components/fluent/icons'
import { MessageBar } from '@/components/fluent/message-bar'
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

  // Reveal the hidden window once initial state is ready, and sync the stored
  // theme preference to the native Windows 11 title bar.
  useEffect(() => {
    if (mode !== 'app') return
    void actions.setTheme(theme.preference).catch(() => {})
    if (sentReady.current) return
    sentReady.current = true
    void actions.settingsReady().catch(() => {})
  }, [mode, actions, theme.preference])

  if (mode === 'none') {
    return (
      <main className="flex h-full items-center justify-center bg-shell p-6">
        <NotInApp />
      </main>
    )
  }

  const updatePending = app.update?.state === 'available' || app.update?.state === 'install_failed'

  return (
    <div className="flex h-full bg-shell text-text-primary select-none">
      {/* Left Windows 11 Settings navigation rail */}
      <aside className="flex w-44 shrink-0 flex-col border-r border-stroke px-2.5 py-3.5" aria-label="Settings sections">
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
                  'relative flex h-9 cursor-default items-center gap-2.5 rounded-md px-3 text-sm transition-colors duration-100',
                  active
                    ? 'bg-subtle-hover font-semibold text-text-primary'
                    : 'font-medium text-text-secondary hover:bg-subtle-hover hover:text-text-primary',
                )}
              >
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute top-2 bottom-2 left-0 w-[3px] rounded-full bg-primary"
                  />
                )}
                <Icon className={cn('size-4 shrink-0', active ? 'text-primary' : 'text-text-secondary')} />
                <span className="truncate">{item.label}</span>
                {item.id === 'about' && updatePending && (
                  <span
                    aria-label="Update available"
                    className={cn(
                      'ml-auto size-2 rounded-full',
                      app.update?.state === 'install_failed' ? 'bg-danger' : 'bg-primary',
                    )}
                  />
                )}
              </button>
            )
          })}
        </nav>

        <div className="mt-auto flex items-center gap-2 border-t border-stroke pt-3 pl-2">
          <BrandMark variant="glyph" className="size-4" />
          <div className="min-w-0">
            <div className="truncate text-xs font-semibold text-text-primary">MaxTokens</div>
            <div className="text-[11px] text-text-tertiary">v{app.update?.current ?? '…'}</div>
          </div>
        </div>
      </aside>

      {/* Main scrollable content area */}
      <main className="flex-1 overflow-y-auto px-6 py-5">
        <div className="mx-auto flex w-full max-w-xl flex-col gap-4">
          {app.keysError && section === 'providers' && <MessageBar intent="danger">{app.keysError}</MessageBar>}
          {section === 'providers' && app.keys && <Providers keys={app.keys} actions={actions} />}
          {section === 'appearance' && (
            <Appearance preference={theme.preference} resolved={theme.resolved} onSelect={theme.setPreference} />
          )}
          {section === 'about' && <About update={app.update} actions={actions} />}
        </div>
      </main>
    </div>
  )
}
