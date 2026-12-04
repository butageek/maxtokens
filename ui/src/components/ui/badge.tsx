// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), styled as a
// Notion tag pill: soft pastel tint, 5 px radius, 11–12 px medium type.

import * as React from 'react'
import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui/slot'

import { cn } from '@/lib/utils'

export const badgeVariants = cva(
  'inline-flex w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-sm border border-transparent px-1.5 py-0.5 text-[11px] leading-3.5 font-medium whitespace-nowrap select-none [&>svg]:pointer-events-none [&>svg]:size-3',
  {
    variants: {
      variant: {
        tint: 'bg-brand-tint text-primary',
        filled: 'bg-primary text-primary-foreground',
        outline: 'border-stroke-strong text-text-secondary',
        subtle: 'bg-segment-active text-text-secondary',
        success: 'bg-success-bg text-success-fg',
        caution: 'bg-caution-bg text-caution-fg',
        danger: 'bg-danger-bg text-danger-fg',
      },
    },
    defaultVariants: {
      variant: 'subtle',
    },
  },
)

function Badge({
  className,
  variant = 'subtle',
  asChild = false,
  ...props
}: React.ComponentProps<'span'> & VariantProps<typeof badgeVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot : 'span'
  return <Comp data-slot="badge" data-variant={variant} className={cn(badgeVariants({ variant }), className)} {...props} />
}

export { Badge }
