import { useState } from 'react'
import { EmptyState } from './components/EmptyState'
import { Header } from './components/Header'
import { NotInApp } from './components/NotInApp'
import { ErrorLine, ProviderCard } from './components/ProviderCard'
import { Settings } from './components/Settings'
import { useApp } from './data/source'

/** The window: app bar, then the provider cards (or the empty state), or the
 * settings view. Everything comes from `useApp` (typed IPC in ipc.ts). */
export default function App() {
  const app = useApp()
  const [refreshing, setRefreshing] = useState(false)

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
    <main className="flex h-full flex-col">
      <Header
        view={app.view}
        usage={usage}
        now={app.now}
        refreshing={refreshing}
        onBack={() => app.setView('main')}
        onRefresh={() => void refresh()}
        onSettings={() => app.setView(settings ? 'main' : 'settings')}
      />

      {app.mode === 'loading' ? null : app.mode === 'none' ? (
        <NotInApp />
      ) : settings ? (
        app.keys && <Settings keys={app.keys} update={app.update} actions={app.actions} />
      ) : (
        <>
          {app.snapshot?.startup_error && (
            <div className="px-4 pt-4">
              <ErrorLine text={app.snapshot.startup_error} />
            </div>
          )}
          {app.snapshot && usage.length === 0 ? (
            <EmptyState store={app.keys?.store ?? null} onAdd={() => app.setView('settings')} />
          ) : (
            <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-4">
              {usage.map((u) => (
                <ProviderCard key={u.provider} usage={u} now={app.now} />
              ))}
            </div>
          )}
        </>
      )}
    </main>
  )
}
