// The tray flyout: Windows 11 Quick Settings Mica card with an app bar,
// elevated provider cards (or onboarding empty state), and a docked update
// footer when a newer release is pending.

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
