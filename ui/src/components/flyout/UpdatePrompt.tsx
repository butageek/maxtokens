// An update is pending: a message bar at the foot of the flyout — Install
// (the official installer, which restarts MaxTokens) and a link to the
// releases. It shows only while there is something to install, and turns
// into the danger bar when the last install did not complete (the status
// line then says where the log is).

import { useState } from 'react'
import { ArrowExportUp16Regular } from '@/components/fluent/icons'

import { MessageBar } from '@/components/fluent/message-bar'
import { Button } from '@/components/ui/button'
import type { UpdateView } from '@/ipc'
import type { AppActions } from '@/data/source'

export function UpdatePrompt({ update, actions }: { update: UpdateView; actions: AppActions }) {
  const [busy, setBusy] = useState<'install' | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (!update.install) return null
  const [label, enabled] = update.install
  const failed = update.state === 'install_failed'
  const working = busy !== null || update.state === 'installing'

  const install = async () => {
    setBusy('install')
    setError(null)
    try {
      await actions.installUpdate()
      // The installer stops and relaunches this app; if we are still here a
      // moment later, it did not get that far (the state event says why).
      setTimeout(() => setBusy(null), 3000)
    } catch (e) {
      setBusy(null)
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <div className="px-3 pt-2 pb-3">
      <MessageBar
        intent={failed ? 'danger' : 'accent'}
        actions={
          <>
            <Button variant="primary" size="sm" disabled={working || !enabled} onClick={() => void install()}>
              {busy === 'install' ? 'Starting…' : label}
            </Button>
            <Button variant="link" size="sm" onClick={() => void actions.openReleasesPage()}>
              Releases
              <ArrowExportUp16Regular />
            </Button>
          </>
        }
      >
        {update.status}
        {error && <span className="block text-danger-fg">{error}</span>}
      </MessageBar>
    </div>
  )
}
