// The tray flyout: a 40 px app bar, the providers (or the empty state), the
// update prompt when one is pending — everything from `useApp` (typed IPC in
// ipc.ts); `useFlyoutBridge` tells the shell what it needs to size and close
// the flyout. Settings live in their own window (components/settings).

import { useRef, useState } from 'react'
import { AppBar } from '@/components/flyout/AppBar'
import { EmptyState } from '@/components/flyout/EmptyState'
import { NotInApp } from '@/components/flyout/NotInApp'
import { ProviderList } from '@/components/flyout/ProviderList'
import { UpdatePrompt } from '@/components/flyout/UpdatePrompt'
import { MessageBar } from '@/components/fluent/message-bar'
import { useFlyoutBridge } from '@/data/flyout'
import { useApp } from '@/data/source'

export default function App() {
  const app = useApp()
  const [refreshing, setRefreshing] = useState(false)
  const surface = useRef<HTMLElement>(null)
  const content = useRef<HTMLDivElement>(null)
  useFlyoutBridge({ mode: app.mode, actions: app.actions, surface, content })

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

  return (
    <main ref={surface} className="flyout">
      {app.mode === 'loading' ? null : app.mode === 'none' ? (
        <NotInApp />
      ) : (
        <div className="flex-1 overflow-y-auto">
          <div ref={content}>
            <AppBar
              usage={usage}
              now={app.now}
              refreshing={refreshing}
              onRefresh={() => void refresh()}
              onSettings={() => void app.actions.openSettings().catch(() => {})}
            />
            {app.snapshot?.startup_error && (
              <div className="px-3 pb-2">
                <MessageBar intent="danger">{app.snapshot.startup_error}</MessageBar>
              </div>
            )}
            {app.snapshot && usage.length === 0 ? (
              <EmptyState store={app.keys?.store ?? null} onAdd={() => void app.actions.openSettings().catch(() => {})} />
            ) : (
              <ProviderList usage={usage} now={app.now} />
            )}
            {app.update && <UpdatePrompt update={app.update} actions={app.actions} />}
          </div>
        </div>
      )}
    </main>
  )
}
