// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), styled as a
// flat Notion input: subtle stone fill resting, crisp white/dark surface with
// soft blue focus ring when active.

import * as React from 'react'

import { cn } from '@/lib/utils'

function Input({ className, type, ...props }: React.ComponentProps<'input'>) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        'h-8 w-full min-w-0 rounded-md border border-stroke-strong bg-surface-muted/70 px-2.5 text-sm text-text-primary transition-[background-color,border-color,box-shadow] duration-100',
        'outline-none select-text placeholder:font-sans placeholder:text-text-tertiary',
        'hover:border-stroke-accessible focus-visible:border-ring focus-visible:bg-surface focus-visible:outline-none focus-visible:shadow-[0_0_0_2px_var(--focus-ring)]',
        'disabled:pointer-events-none disabled:border-stroke-disabled disabled:bg-surface-disabled disabled:text-text-disabled',
        'aria-invalid:border-danger aria-invalid:shadow-[0_0_0_2px_var(--danger-border)]',
        className,
      )}
      {...props}
    />
  )
}

export { Input }
