// The flyout's top row (40 px, no border — the hairlines between providers
// are the only rules): the wordmark, one status dot per provider (the same
// `dotStatus` as the provider headers, so a glance at the bar says whether
// anything needs attention), then refresh and settings at the right.

import { ArrowClockwise16Regular, Settings16Regular } from '@/components/fluent/icons'

import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { Usage } from '@/types'
import { PresenceDot } from './PresenceDot'

export function AppBar({
  usage,
  now,
  refreshing,
  onRefresh,
  onSettings,
}: {
  usage: Usage[]
  now: number
  refreshing: boolean
  onRefresh: () => void
  onSettings: () => void
}) {
  return (
    <header className="flex h-10 shrink-0 items-center gap-2 pr-1.5 pl-3">
      <h1 className="text-xs font-semibold text-text-secondary">MaxTokens</h1>
      {usage.length > 0 && (
        <ul className="flex items-center gap-1" aria-label="Provider status">
          {usage.map((u) => (
            <li key={u.provider}>
              <PresenceDot usage={u} now={now} />
            </li>
          ))}
        </ul>
      )}
      <div className="ml-auto flex items-center gap-0.5">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button variant="subtle" size="icon-sm" aria-label="Refresh" disabled={refreshing} onClick={onRefresh}>
              <ArrowClockwise16Regular className={refreshing ? 'motion-safe:animate-spin' : undefined} />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">Refresh</TooltipContent>
        </Tooltip>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button variant="subtle" size="icon-sm" aria-label="Settings" onClick={onSettings}>
              <Settings16Regular />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">Settings</TooltipContent>
        </Tooltip>
      </div>
    </header>
  )
}
