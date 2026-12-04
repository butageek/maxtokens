// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License): Radix
// Progress (role="progressbar", aria-valuenow/min/max) styled as a clean
// rounded-pill quota track.

import * as React from 'react'
import { Progress as ProgressPrimitive, ProgressIndicator as ProgressIndicatorPrimitive } from 'radix-ui/progress'

import { cn } from '@/lib/utils'

function Progress({
  className,
  indicatorClassName,
  value,
  ...props
}: React.ComponentProps<typeof ProgressPrimitive> & { indicatorClassName?: string }) {
  const clamped = Math.max(0, Math.min(100, value ?? 0))
  return (
    <ProgressPrimitive data-slot="progress" value={clamped} className={cn('relative h-1.5 w-full overflow-hidden rounded-full bg-track', className)} {...props}>
      <ProgressIndicatorPrimitive
        data-slot="progress-indicator"
        className={cn('h-full w-full flex-1 rounded-full bg-bar-ok transition-transform duration-300 ease-out motion-reduce:transition-none', indicatorClassName)}
        style={{ transform: `translateX(-${100 - clamped}%)` }}
      />
    </ProgressPrimitive>
  )
}

export { Progress }
