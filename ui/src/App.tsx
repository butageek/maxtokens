import { useRef, useState } from 'react'
import { EmptyState } from './components/EmptyState'
import { Header } from './components/Header'
import { NotInApp } from './components/NotInApp'
import { ErrorLine, ProviderList } from './components/Provider'
import { Settings } from './components/Settings'
import { useFlyoutBridge } from './data/flyout'
import { useApp } from './data/source'

/** The flyout's content: a 36 px header, then the providers (or the empty
 * state), with the settings slide-over on top. Everything comes from
 * `useApp` (typed IPC in ipc.ts); `useFlyoutBridge` tells the shell what it
 * needs to size, place and close the flyout. */
export default function App() {
  const app = useApp()
  const [refreshing, setRefreshing] = useState(false)
  const surface = useRef<HTMLElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const settingsContent = useRef<HTMLDivElement>(null)
  useFlyoutBridge({ mode: app.mode, actions: app.actions, view: app.view, setView: app.setView, surface, content, settings: settingsContent })

  const refresh = async () => {
    if (refreshing) return
    setRefreshing(true)
    try {
      await app.actions.refresh()
    } finally {
      // The fresh readings land through the usage event a moment later.
      setTimeout(() => setRefreshing(false), 800)
    }
  }

  const usage = app.snapshot?.usage ?? []
  const settings = app.view === 'settings'

  return (
    <main ref={surface} className="flyout">
      {app.mode === 'loading' ? null : app.mode === 'none' ? (
        <NotInApp />
      ) : (
        <>
          <div className="flex-1 overflow-y-auto" inert={settings}>
            <div ref={content}>
              <Header refreshing={refreshing} onRefresh={() => void refresh()} onSettings={() => app.setView(settings ? 'main' : 'settings')} />
              {app.snapshot?.startup_error && (
                <div className="px-3">
                  <ErrorLine text={app.snapshot.startup_error} />
                </div>
              )}
              {app.snapshot && usage.length === 0 ? (
                <EmptyState store={app.keys?.store ?? null} onAdd={() => app.setView('settings')} />
              ) : (
                <ProviderList usage={usage} now={app.now} />
              )}
            </div>
          </div>
          {app.keys && (
            <Settings
              ref={settingsContent}
              open={settings}
              onBack={() => app.setView('main')}
              keys={app.keys}
              update={app.update}
              actions={app.actions}
            />
          )}
        </>
      )}
    </main>
  )
}
