// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License): Radix
// Tooltip. Restyled for Fluent 2 — a small surface with a hairline and
// Fluent's shadow-16, 12 px type, 8 px radius, no arrow; it rests 400 ms
// before showing (Fluent's hover delay for a description). Wrap the app
// once in `TooltipProvider`.

import * as React from 'react'
import {
  Tooltip as TooltipPrimitive,
  TooltipContent as TooltipContentPrimitive,
  TooltipPortal as TooltipPortalPrimitive,
  TooltipProvider as TooltipProviderPrimitive,
  TooltipTrigger as TooltipTriggerPrimitive,
} from 'radix-ui/tooltip'

import { cn } from '@/lib/utils'

function TooltipProvider({ delayDuration = 400, ...props }: React.ComponentProps<typeof TooltipProviderPrimitive>) {
  return <TooltipProviderPrimitive data-slot="tooltip-provider" delayDuration={delayDuration} {...props} />
}

function Tooltip(props: React.ComponentProps<typeof TooltipPrimitive>) {
  return <TooltipPrimitive data-slot="tooltip" {...props} />
}

function TooltipTrigger(props: React.ComponentProps<typeof TooltipTriggerPrimitive>) {
  return <TooltipTriggerPrimitive data-slot="tooltip-trigger" {...props} />
}

function TooltipContent({ className, sideOffset = 4, children, ...props }: React.ComponentProps<typeof TooltipContentPrimitive>) {
  return (
    <TooltipPortalPrimitive>
      <TooltipContentPrimitive
        data-slot="tooltip-content"
        sideOffset={sideOffset}
        className={cn(
          'z-50 max-w-60 rounded-lg border border-stroke bg-popover px-2 py-1 text-xs leading-4 text-popover-foreground shadow-16 motion-safe:animate-fade-in data-[state=closed]:motion-safe:animate-fade-out',
          className,
        )}
        {...props}
      >
        {children}
      </TooltipContentPrimitive>
    </TooltipPortalPrimitive>
  )
}

export { Tooltip, TooltipTrigger, TooltipContent, TooltipProvider }
