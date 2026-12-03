import { IconButton } from './IconButton'
import { RefreshIcon, SettingsIcon } from './icons'

/** The flyout's top row: the name, then refresh and settings — 36 px, no
 * border; the hairlines between providers are the only rules. */
export function Header({
  refreshing,
  onRefresh,
  onSettings,
}: {
  refreshing: boolean
  onRefresh: () => void
  onSettings: () => void
}) {
  return (
    <header className="flex h-9 shrink-0 items-center gap-1 pr-1.5 pl-3">
      <h1 className="text-[11px] font-semibold tracking-[0.08em] text-slate-400 uppercase dark:text-slate-500">MaxTokens</h1>
      <div className="ml-auto flex items-center gap-0.5">
        <IconButton label="Refresh" onPress={onRefresh} disabled={refreshing}>
          <RefreshIcon className={refreshing ? 'animate-spin' : undefined} />
        </IconButton>
        <IconButton label="Settings" onPress={onSettings}>
          <SettingsIcon />
        </IconButton>
      </div>
    </header>
  )
}
