// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), restyled for
// Fluent 2: the surface behind a 1 px outline, and on focus the 2 px brand
// underline Fluent draws under a field (an inset shadow, so nothing moves).

import * as React from 'react'

import { cn } from '@/lib/utils'

function Input({ className, type, ...props }: React.ComponentProps<'input'>) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        'h-8 w-full min-w-0 rounded-md border border-stroke-strong bg-surface px-2 text-sm text-text-primary transition-[border-color,box-shadow] duration-100',
        'outline-none select-text placeholder:font-sans placeholder:text-text-tertiary',
        'hover:border-stroke-accessible focus-visible:border-stroke-accessible focus-visible:inset-shadow-[0_-2px_0_0_var(--ring)]',
        'disabled:pointer-events-none disabled:border-stroke-disabled disabled:bg-surface-disabled disabled:text-text-disabled',
        'aria-invalid:border-danger aria-invalid:inset-shadow-[0_-2px_0_0_var(--danger)]',
        className,
      )}
      {...props}
    />
  )
}

export { Input }
