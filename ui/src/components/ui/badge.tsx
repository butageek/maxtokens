// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), restyled as
// the Fluent 2 Badge: a 20 px pill, 12 px semibold. `tint` is the brand tint
// (Fluent's default badge look), `outline` the quiet one, `success`,
// `caution` and `danger` the status tints (a message bar's colours).

import * as React from 'react'
import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui/slot'

import { cn } from '@/lib/utils'

export const badgeVariants = cva(
  'inline-flex w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-full border border-transparent px-1.5 text-xs leading-4 font-semibold whitespace-nowrap select-none [&>svg]:pointer-events-none [&>svg]:size-3',
  {
    variants: {
      variant: {
        tint: 'bg-brand-tint text-primary',
        filled: 'bg-primary text-primary-foreground',
        outline: 'border-stroke-strong text-text-secondary',
        subtle: 'bg-subtle-hover text-text-secondary',
        success: 'bg-success-bg text-success-fg',
        caution: 'bg-caution-bg text-caution-fg',
        danger: 'bg-danger-bg text-danger-fg',
      },
    },
    defaultVariants: {
      variant: 'tint',
    },
  },
)

function Badge({
  className,
  variant = 'tint',
  asChild = false,
  ...props
}: React.ComponentProps<'span'> & VariantProps<typeof badgeVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot : 'span'
  return <Comp data-slot="badge" data-variant={variant} className={cn(badgeVariants({ variant }), className)} {...props} />
}

export { Badge }
