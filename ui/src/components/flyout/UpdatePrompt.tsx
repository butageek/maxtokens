// Docked update footer at the base of the flyout: shows only when a newer
// release is available or an install failed, with a crisp primary Install
// action and a Releases link.

import { useState } from 'react'
import { ArrowDownload16Regular, ArrowExportUp16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'
import type { AppActions } from '@/data/source'
import type { UpdateView } from '@/ipc'
import { cn } from '@/lib/utils'

export function UpdatePrompt({ update, actions }: { update: UpdateView; actions: AppActions }) {
  const [busy, setBusy] = useState<'install' | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (!update.install) return null
  const [, enabled] = update.install
  const failed = update.state === 'install_failed'
  const installing = update.state === 'installing'
  const working = busy !== null || installing
  const shortText = update.version && !failed ? `v${update.version} available` : update.status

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
    <footer
      role={failed ? 'alert' : 'status'}
      className={cn(
        'flex flex-col gap-1.5 border-t px-3.5 py-2.5',
        failed ? 'border-danger-border bg-danger-bg' : 'border-stroke bg-brand-tint',
      )}
    >
      <div className="flex items-center gap-2">
        <ArrowDownload16Regular className={cn('size-4 shrink-0', failed ? 'text-danger-fg' : 'text-primary')} />
        <span className="min-w-0 flex-1 truncate text-xs font-medium text-text-primary">{shortText}</span>
        <Button variant="link" size="sm" className="px-1" onClick={() => void actions.openReleasesPage()}>
          Notes
          <ArrowExportUp16Regular className="size-3.5" />
        </Button>
        <Button variant="primary" size="sm" disabled={working || !enabled} onClick={() => void install()}>
          {busy === 'install' ? 'Starting…' : installing ? 'Installing…' : failed ? 'Retry' : 'Install'}
        </Button>
      </div>
      {error && <p className="text-xs text-danger-fg">{error}</p>}
      {failed && !error && update.status && <p className="text-xs text-danger-fg">{update.status}</p>}
    </footer>
  )
}
