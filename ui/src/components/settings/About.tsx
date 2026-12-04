// The "About" settings section (Notion style): flat hairline-separated rows
// for version identity, in-place update controls, and GitHub Releases link.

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

  const hasAlert = Boolean(error || update?.state === 'install_failed' || update?.state === 'failed')

  return (
    <section aria-labelledby="about-heading">
      <header className="border-b border-stroke pb-3.5">
        <h1 id="about-heading" className="text-base font-semibold tracking-[-0.01em] text-text-primary">
          About
        </h1>
        <p className="mt-1 text-xs text-text-secondary">Version details and in-place updates.</p>
      </header>

      <div className="divide-y divide-stroke">
        <div className="flex items-center gap-3 py-4.5">
          <BrandMark variant="tile" className="size-10" />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-semibold text-text-primary">MaxTokens</h2>
              <Badge variant="subtle">v{update?.current ?? '…'}</Badge>
            </div>
            <p className="mt-0.5 text-xs text-text-secondary">See your limits before you hit them.</p>
          </div>
        </div>

        <div className="py-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0">
              <h2 className="text-sm font-medium text-text-primary">Updates</h2>
              <p className="mt-0.5 text-xs text-text-secondary">
                {!hasAlert && update?.status ? update.status : 'Check GitHub for a newer release.'}
              </p>
            </div>
            <div className="flex items-center gap-2">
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
            </div>
          </div>

          {error ? (
            <MessageBar intent="danger" className="mt-3">
              {error}
            </MessageBar>
          ) : update?.state === 'install_failed' || update?.state === 'failed' ? (
            <MessageBar intent={update.state === 'install_failed' ? 'danger' : 'caution'} className="mt-3">
              {update.status}
            </MessageBar>
          ) : null}
        </div>

        <div className="flex items-center justify-between gap-4 py-4">
          <div className="min-w-0">
            <h2 className="text-sm font-medium text-text-primary">Release notes</h2>
            <p className="mt-0.5 text-xs text-text-secondary">Read changelogs and download portable builds on GitHub.</p>
          </div>
          <Button variant="outline" onClick={() => void actions.openReleasesPage()}>
            Releases
            <ArrowExportUp16Regular />
          </Button>
        </div>
      </div>
    </section>
  )
}
