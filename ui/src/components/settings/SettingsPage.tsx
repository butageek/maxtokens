// The settings window's page (routes.ts: `?view=settings`): the provider keys
// under "Providers", version and updates under "About". It tells the shell
// once it has painted (`settingsReady`), so the window is never shown blank.
// A decorated, resizable window with ordinary scrollbars — room the flyout's
// slide-over never had.

import { useEffect, useRef } from 'react'

import { About } from './About'
import { Providers } from './Providers'
import { NotInApp } from '@/components/flyout/NotInApp'
import { MessageBar } from '@/components/fluent/message-bar'
import { Separator } from '@/components/ui/separator'
import { useApp } from '@/data/source'

export function SettingsPage() {
  const app = useApp({ tick: false, loadUsage: false })
  const { mode, actions } = app
  const sentReady = useRef(false)

  useEffect(() => {
    if (mode !== 'app' || sentReady.current) return
    sentReady.current = true
    void actions.settingsReady().catch(() => {})
  }, [mode, actions])

  return (
    <main className="h-full overflow-y-auto">
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-5 px-6 pt-5 pb-6">
        <header className="flex h-7 items-center gap-2">
          <h1 className="text-xl leading-7 font-semibold">Settings</h1>
          <span className="ml-auto text-xs text-text-tertiary">MaxTokens v{app.update?.current ?? '…'}</span>
        </header>
        {mode === 'none' ? (
          <NotInApp />
        ) : (
          <>
            {app.keysError && <MessageBar intent="danger">{app.keysError}</MessageBar>}
            {app.keys && <Providers keys={app.keys} actions={actions} />}
            <Separator />
            <About update={app.update} actions={actions} />
          </>
        )}
      </div>
    </main>
  )
}
