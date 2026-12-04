// The "About" settings page (Design 1): elevated hero card with Concept 1
// brand tile, version badge, update check/install actions, and releases link.

import { useState } from 'react'

import { BrandMark } from '@/components/fluent/brand-mark'
import { ArrowClockwise16Regular, ArrowDownload16Regular, ArrowExportUp16Regular } from '@/components/fluent/icons'
import { MessageBar } from '@/components/fluent/message-bar'
import { Badge } from '@/components/ui/badge'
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
      setTimeout(() => setBusy(null), 3000)
    } catch (e) {
      setBusy(null)
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <section aria-labelledby="about-heading">
      <h1 id="about-heading" className="text-2xl font-semibold tracking-tight text-text-primary">
        About
      </h1>
      <p className="mt-1 text-xs text-text-secondary">Version details and in-place updates.</p>

      <div className="mt-4 rounded-lg border border-stroke bg-surface-card p-4 shadow-card">
        <div className="flex items-center gap-3.5">
          <BrandMark variant="tile" className="size-12" />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 className="text-lg font-semibold text-text-primary">MaxTokens</h2>
              <Badge variant="subtle">v{update?.current ?? '…'}</Badge>
            </div>
            <p className="mt-0.5 text-xs text-text-secondary">See your limits before you hit them.</p>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-stroke pt-3.5">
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
          <Button variant="link" className="ml-auto" onClick={() => void actions.openReleasesPage()}>
            Releases
            <ArrowExportUp16Regular />
          </Button>
        </div>

        {error ? (
          <MessageBar intent="danger" className="mt-3">
            {error}
          </MessageBar>
        ) : update?.state === 'install_failed' || update?.state === 'failed' ? (
          <MessageBar intent={update.state === 'install_failed' ? 'danger' : 'caution'} className="mt-3">
            {update.status}
          </MessageBar>
        ) : (
          update?.status && <p className="mt-2.5 text-xs text-text-tertiary">{update.status}</p>
        )}
      </div>
    </section>
  )
}
