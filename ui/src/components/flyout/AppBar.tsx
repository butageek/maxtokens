// The flyout's header bar: Concept 1 gauge+spark brand mark, MaxTokens title,
// and two subtle bordered Windows 11 icon buttons (Refresh and Settings).

import { BrandMark } from '@/components/fluent/brand-mark'
import { ArrowClockwise16Regular, Settings16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

export function AppBar({
  refreshing,
  onRefresh,
  onSettings,
}: {
  refreshing: boolean
  onRefresh: () => void
  onSettings: () => void
}) {
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 px-3.5 pt-1">
      <BrandMark variant="glyph" className="size-5" />
      <h1 className="text-base font-semibold tracking-tight text-text-primary">MaxTokens</h1>
      <div className="ml-auto flex items-center gap-1.5">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="outline"
              size="icon-sm"
              className="size-7 rounded-md border-stroke bg-surface-card text-text-secondary hover:bg-subtle-hover hover:text-text-primary"
              aria-label="Refresh"
              disabled={refreshing}
              onClick={onRefresh}
            >
              <ArrowClockwise16Regular className={refreshing ? 'motion-safe:animate-spin' : undefined} />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">Refresh</TooltipContent>
        </Tooltip>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="outline"
              size="icon-sm"
              className="size-7 rounded-md border-stroke bg-surface-card text-text-secondary hover:bg-subtle-hover hover:text-text-primary"
              aria-label="Settings"
              onClick={onSettings}
            >
              <Settings16Regular />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">Settings</TooltipContent>
        </Tooltip>
      </div>
    </header>
  )
}
