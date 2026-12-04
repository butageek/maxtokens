// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), styled for a
// calm Notion aesthetic: medium weight, whisper-quiet borders, neutral hover
// fills, and Notion blue primary actions.

import * as React from 'react'
import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui/slot'

import { cn } from '@/lib/utils'

const FOCUS = 'focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring'
const DISABLED = 'disabled:pointer-events-none disabled:opacity-45'

export const buttonVariants = cva(
  [
    'inline-flex shrink-0 cursor-default items-center justify-center gap-1.5 rounded-md border border-transparent font-medium whitespace-nowrap select-none',
    'transition-[background-color,border-color,color,opacity] duration-100 ease-out',
    '[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*="size-"])]:size-4',
    DISABLED,
    FOCUS,
  ].join(' '),
  {
    variants: {
      variant: {
        primary: 'bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-pressed',
        outline:
          'border-stroke-strong bg-surface text-text-primary hover:bg-subtle-hover active:bg-subtle-pressed',
        subtle:
          'bg-transparent text-text-secondary hover:bg-subtle-hover hover:text-text-primary active:bg-subtle-pressed',
        transparent: 'bg-transparent text-text-secondary hover:text-text-primary active:text-text-primary',
        danger:
          'bg-transparent text-danger-fg hover:bg-danger-bg active:bg-danger-bg/80',
        link: 'text-link underline-offset-4 hover:text-link-hover hover:underline active:text-link-pressed',
      },
      size: {
        sm: 'h-6 gap-1 px-2 text-xs',
        md: 'h-7.5 px-2.5 text-xs',
        'icon-sm': 'size-6',
        'icon-md': 'size-7.5 [&_svg:not([class*="size-"])]:size-4',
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
