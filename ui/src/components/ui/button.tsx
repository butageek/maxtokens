// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License): the same
// shape (cva variants, `asChild` through Radix Slot), restyled for Fluent 2.
//
// Appearances are Fluent's: `primary` (brand), `outline` (the everyday
// Windows button), `subtle` (transparent until hovered — icon buttons),
// `transparent` (never tinted; inside another control) and `link`. Sizes follow Fluent
// too: `sm` 24 px / 12 px type, `md` 32 px / 13 px, and the square `icon-sm`
// / `icon-md`. Feedback is colour only (100 ms, Fluent's ease); the pointer
// stays an arrow, as in Windows. Icons size themselves to 16 px (20 on
// `icon-md`) unless given a `size-*` class.

import * as React from 'react'
import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui/slot'

import { cn } from '@/lib/utils'

// Fluent's focus stroke on a button sits inside it: 1 px of the outer
// colour at the edge, then the 2 px stroke (index.css has the outside one).
const FOCUS = 'focus-visible:-outline-offset-3 focus-visible:inset-shadow-[0_0_0_1px_var(--focus-outer)]'
const DISABLED = 'disabled:pointer-events-none'

export const buttonVariants = cva(
  [
    'inline-flex shrink-0 cursor-default items-center justify-center gap-1.5 rounded-md border border-transparent font-semibold whitespace-nowrap select-none',
    'transition-[background-color,border-color,color] duration-100 ease-[cubic-bezier(0.33,0,0.67,1)]',
    '[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*="size-"])]:size-4',
    DISABLED,
    FOCUS,
  ].join(' '),
  {
    variants: {
      variant: {
        primary: cn(
          'bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-pressed',
          'disabled:border-transparent disabled:bg-surface-disabled disabled:text-text-disabled',
        ),
        outline: cn(
          'border-stroke-strong bg-surface text-text-primary hover:bg-surface-muted active:bg-subtle-pressed',
          'disabled:border-stroke-disabled disabled:bg-surface-disabled disabled:text-text-disabled',
        ),
        subtle: cn(
          'bg-transparent text-text-secondary hover:bg-subtle-hover hover:text-text-primary active:bg-subtle-pressed',
          'disabled:text-text-disabled',
        ),
        transparent: cn(
          'bg-transparent text-text-secondary hover:text-text-primary active:text-text-primary',
          'disabled:text-text-disabled',
        ),
        // A Fluent link: the brand colour, underlined on hover.
        link: 'text-link underline-offset-4 hover:text-link-hover hover:underline active:text-link-pressed disabled:text-text-disabled',
      },
      size: {
        sm: 'h-6 gap-1 px-2 text-xs',
        md: 'h-8 px-3 text-sm',
        'icon-sm': 'size-6',
        'icon-md': 'size-8 [&_svg:not([class*="size-"])]:size-5',
      },
    },
    defaultVariants: {
      variant: 'outline',
      size: 'md',
    },
  },
)

function Button({
  className,
  variant = 'outline',
  size = 'md',
  asChild = false,
  type = 'button',
  ...props
}: React.ComponentProps<'button'> & VariantProps<typeof buttonVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot : 'button'
  return <Comp data-slot="button" data-variant={variant} data-size={size} type={type} className={cn(buttonVariants({ variant, size }), className)} {...props} />
}

export { Button }
