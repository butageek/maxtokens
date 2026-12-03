// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License): Radix
// Progress (role="progressbar", aria-valuenow/min/max). Restyled for
// Fluent 2: a 2 px track (Fluent's medium bar) on `--track`, filled by the
// brand colour — `indicatorClassName` swaps in a status colour — easing in
// over 300 ms.

import * as React from 'react'
import { Progress as ProgressPrimitive, ProgressIndicator as ProgressIndicatorPrimitive } from 'radix-ui/progress'

import { cn } from '@/lib/utils'

function Progress({
  className,
  indicatorClassName,
  value,
  ...props
}: React.ComponentProps<typeof ProgressPrimitive> & { indicatorClassName?: string }) {
  return (
    <ProgressPrimitive data-slot="progress" className={cn('relative h-0.5 w-full overflow-hidden rounded-full bg-track', className)} {...props}>
      <ProgressIndicatorPrimitive
        data-slot="progress-indicator"
        className={cn('h-full w-full flex-1 bg-primary transition-transform duration-300 ease-out motion-reduce:transition-none', indicatorClassName)}
        style={{ transform: `translateX(-${100 - (value ?? 0)}%)` }}
      />
    </ProgressPrimitive>
  )
}

export { Progress }
