// The tray flyout: Notion/Orca-inspired crisp paper card with a Detailed |
// Compact switcher, Left/Used % toggle, compact drill-in detail view, and a
// docked update footer when a newer release is pending.

import { useRef, useState } from 'react'
import { AppBar } from '@/components/flyout/AppBar'
import { EmptyState } from '@/components/flyout/EmptyState'
import { NotInApp } from '@/components/flyout/NotInApp'
import { ProviderDetail, ProviderList } from '@/components/flyout/ProviderList'
import { UpdatePrompt } from '@/components/flyout/UpdatePrompt'
import { MessageBar } from '@/components/fluent/message-bar'
import { useFlyoutBridge } from '@/data/flyout'
import { useDisplayPrefs, type FlyoutMode } from '@/data/prefs'
import { useApp } from '@/data/source'
import type { ProviderId } from '@/types'

export default function App() {
  const app = useApp()
  const prefs = useDisplayPrefs()
  const [refreshing, setRefreshing] = useState(false)
  const [selectedProvider, setSelectedProvider] = useState<ProviderId | null>(null)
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

  const openSettings = () => void app.actions.openSettings().catch(() => {})

  const handleLayoutChange = (next: FlyoutMode) => {
    prefs.setLayout(next)
    if (next === 'detailed') setSelectedProvider(null)
  }

  const usage = app.snapshot?.usage ?? []
  const isEmpty = Boolean(app.snapshot && usage.length === 0)
  const detailUsage =
    prefs.layout === 'compact' && selectedProvider ? (usage.find((u) => u.provider === selectedProvider) ?? null) : null

  return (
    <main ref={surface} className="flyout">
      {app.mode === 'loading' ? null : app.mode === 'none' ? (
        <NotInApp />
      ) : (
        <div className="flex-1 overflow-y-auto">
          <div ref={content}>
            {detailUsage ? (
              <ProviderDetail
                usage={detailUsage}
                now={app.now}
                metric={prefs.metric}
                refreshing={refreshing}
                onBack={() => setSelectedProvider(null)}
                onToggleMetric={prefs.toggleMetric}
                onRefresh={() => void refresh()}
                onSettings={openSettings}
              />
            ) : (
              <>
                <AppBar
                  refreshing={refreshing}
                  onRefresh={() => void refresh()}
                  onSettings={openSettings}
                  showControls={!isEmpty}
                  layout={prefs.layout}
                  onLayoutChange={handleLayoutChange}
                  metric={prefs.metric}
                  onToggleMetric={prefs.toggleMetric}
                />
                {app.snapshot?.startup_error && (
                  <div className="px-3.5 pt-2.5">
                    <MessageBar intent="danger">{app.snapshot.startup_error}</MessageBar>
                  </div>
                )}
                {isEmpty ? (
                  <EmptyState store={app.keys?.store ?? null} onAdd={openSettings} />
                ) : (
                  <ProviderList
                    usage={usage}
                    now={app.now}
                    layout={prefs.layout}
                    metric={prefs.metric}
                    onSelect={(id) => setSelectedProvider(id)}
                  />
                )}
              </>
            )}
            {app.update && <UpdatePrompt update={app.update} actions={app.actions} />}
          </div>
        </div>
      )}
    </main>
  )
}
