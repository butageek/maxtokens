import type { Usage } from '../types'
import { DOT_LABEL, dotStatus } from '../lib/format'
import { IconButton } from './IconButton'
import { ArrowLeftIcon, RefreshIcon, SettingsIcon } from './icons'

/** Status dot colours (`lib/format.ts` `dotStatus`). */
export const DOT: Record<ReturnType<typeof dotStatus>, string> = {
  ok: 'bg-emerald-500',
  warn: 'bg-amber-500',
  error: 'bg-rose-500',
  waiting: 'animate-pulse bg-slate-400 dark:bg-slate-600',
}

/** The app bar: name, one status dot per provider, refresh, settings. */
export function Header({
  view,
  usage,
  now,
  refreshing,
  onBack,
  onRefresh,
  onSettings,
}: {
  view: 'main' | 'settings'
  usage: Usage[]
  now: number
  refreshing: boolean
  onBack: () => void
  onRefresh: () => void
  onSettings: () => void
}) {
  const settings = view === 'settings'
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 border-b border-slate-200 px-4 dark:border-slate-800">
      {settings && (
        <IconButton label="Back" onPress={onBack}>
          <ArrowLeftIcon />
        </IconButton>
      )}
      <h1 className="text-base font-semibold tracking-tight">{settings ? 'Settings' : 'MaxTokens'}</h1>
      {!settings && usage.length > 0 && (
        <div className="ml-2 flex items-center gap-2" role="img" aria-label="Provider status">
          {usage.map((u) => {
            const status = dotStatus(u, now)
            return (
              <span
                key={u.provider}
                className={`inline-block h-2 w-2 rounded-full ${DOT[status]}`}
                title={`${u.name}: ${DOT_LABEL[status]}`}
              />
            )
          })}
        </div>
      )}
      <div className="ml-auto flex items-center gap-2">
        {!settings && (
          <IconButton label="Refresh" onPress={onRefresh} disabled={refreshing}>
            <RefreshIcon className={`h-4 w-4 ${refreshing ? 'animate-spin' : ''}`} />
          </IconButton>
        )}
        <IconButton label={settings ? 'Close settings' : 'Settings'} onPress={onSettings} pressed={settings}>
          <SettingsIcon />
        </IconButton>
      </div>
    </header>
  )
}
