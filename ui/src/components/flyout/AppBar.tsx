// Notion/Orca-inspired flyout header: "Usage · all providers" with a subtle
// refresh trigger, right-aligned Left/Used metric toggle and Settings button,
// plus the Detailed | Compact segmented switcher underneath.

import { ArrowClockwise16Regular, ArrowSort16Regular, Settings16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { FlyoutMode, QuotaMetric } from '@/data/prefs'
import { cn } from '@/lib/utils'

export function AppBar({
  refreshing,
  onRefresh,
  onSettings,
  showControls,
  layout,
  onLayoutChange,
  metric,
  onToggleMetric,
}: {
  refreshing: boolean
  onRefresh: () => void
  onSettings: () => void
  showControls: boolean
  layout: FlyoutMode
  onLayoutChange: (next: FlyoutMode) => void
  metric: QuotaMetric
  onToggleMetric: () => void
}) {
  return (
    <header className="shrink-0 border-b border-stroke">
      <div className="flex items-center gap-1.5 px-3.5 pt-3 pb-2">
        <div className="flex min-w-0 items-baseline gap-1.5">
          <h1 className="text-sm font-semibold tracking-[-0.01em] text-text-primary">Usage</h1>
          <span className="text-xs text-text-tertiary" aria-hidden="true">
            ·
          </span>
          <span className="truncate text-xs text-text-secondary">all providers</span>
        </div>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="subtle"
              size="icon-sm"
              className="size-6 text-text-secondary hover:text-text-primary"
              aria-label="Refresh"
              disabled={refreshing}
              onClick={onRefresh}
            >
              <ArrowClockwise16Regular className={cn('size-3.5', refreshing && 'motion-safe:animate-spin')} />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">Refresh</TooltipContent>
        </Tooltip>

        <div className="ml-auto flex items-center gap-0.5">
          {showControls && <MetricToggle metric={metric} onToggle={onToggleMetric} />}
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="subtle"
                size="icon-sm"
                className="size-6 text-text-secondary hover:text-text-primary"
                aria-label="Settings"
                onClick={onSettings}
              >
                <Settings16Regular className="size-3.5" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="bottom">Settings</TooltipContent>
          </Tooltip>
        </div>
      </div>

      {showControls && (
        <div className="px-3.5 pb-2.5">
          <div
            role="tablist"
            aria-label="Flyout layout"
            className="grid grid-cols-2 rounded-lg border border-stroke bg-surface p-0.5"
          >
            {(['detailed', 'compact'] as const).map((mode) => {
              const active = layout === mode
              return (
                <button
                  key={mode}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => onLayoutChange(mode)}
                  className={cn(
                    'h-6.5 cursor-default rounded-[6px] text-xs transition-colors duration-100',
                    active
                      ? 'bg-segment-active font-medium text-text-primary'
                      : 'font-normal text-text-secondary hover:text-text-primary',
                  )}
                >
                  {mode === 'detailed' ? 'Detailed' : 'Compact'}
                </button>
              )
            })}
          </div>
        </div>
      )}
    </header>
  )
}

export function MetricToggle({ metric, onToggle }: { metric: QuotaMetric; onToggle: () => void }) {
  const label = metric === 'left' ? 'Left' : 'Used'
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="subtle"
          size="sm"
          className="h-6 gap-1 px-1.5 text-xs font-medium text-text-secondary hover:text-text-primary"
          aria-label={`Showing ${label.toLowerCase()} percentage. Click to switch.`}
          onClick={onToggle}
        >
          <span>{label}</span>
          <ArrowSort16Regular className="size-3.5 text-text-tertiary" />
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom">
        {metric === 'left' ? 'Showing remaining quota — click for used %' : 'Showing used quota — click for remaining %'}
      </TooltipContent>
    </Tooltip>
  )
}
