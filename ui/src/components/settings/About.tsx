// The "About" section: the version, and updates — Check (the answer arrives
// through the update event), Install (the official installer, which restarts
// MaxTokens), the releases page, and the updater's status.

import { useState } from 'react'

import { MessageBar } from '@/components/fluent/message-bar'
import { ArrowClockwise16Regular, ArrowDownload16Regular, ArrowExportUp16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'
import type { AppActions } from '@/data/source'
import type { UpdateView } from '@/ipc'

export function About({ update, actions }: { update: UpdateView | null; actions: AppActions }) {
  const [busy, setBusy] = useState<'check' | 'install' | null>(null)
  const [error, setError] = useState<string | null>(null)
  const working = update?.state === 'checking' || update?.state === 'installing' || busy !== null
  const checking = update?.state === 'checking' || busy === 'check'

  const check = async () => {
    setBusy('check')
    try {
      await actions.checkForUpdates()
    } finally {
      setTimeout(() => setBusy(null), 1500)
    }
  }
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
    <section aria-labelledby="about-heading">
      <h2 id="about-heading" className="text-lg font-semibold">
        About
      </h2>
      <div className="mt-3 flex items-baseline gap-2">
        <span className="text-sm font-semibold">MaxTokens</span>
        <span className="text-xs text-text-tertiary">version {update?.current ?? '…'}</span>
      </div>
      <p className="text-xs text-text-secondary">See your limits before you hit them.</p>
      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        {update?.install && (
          <Button variant="primary" onClick={() => void install()} disabled={working || !update.install[1]}>
            <ArrowDownload16Regular />
            {busy === 'install' ? 'Starting…' : update.install[0]}
          </Button>
        )}
        <Button onClick={() => void check()} disabled={working}>
          <ArrowClockwise16Regular className={checking ? 'motion-safe:animate-spin' : undefined} />
          {checking ? 'Checking…' : 'Check for updates'}
        </Button>
        <Button variant="link" onClick={() => void actions.openReleasesPage()}>
          Releases
          <ArrowExportUp16Regular />
        </Button>
      </div>
      {error ? (
        <MessageBar intent="danger" className="mt-2">
          {error}
        </MessageBar>
      ) : update?.state === 'install_failed' || update?.state === 'failed' ? (
        <MessageBar intent={update.state === 'install_failed' ? 'danger' : 'caution'} className="mt-2">
          {update.status}
        </MessageBar>
      ) : (
        update?.status && <p className="mt-1.5 text-xs text-text-tertiary">{update.status}</p>
      )}
    </section>
  )
}
