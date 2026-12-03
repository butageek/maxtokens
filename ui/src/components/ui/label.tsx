// Adapted from shadcn/ui (https://ui.shadcn.com, MIT License), restyled for
// Fluent 2: 12 px semibold, the caption Windows puts above a field.

import * as React from 'react'
import { Label as LabelPrimitive } from 'radix-ui/label'

import { cn } from '@/lib/utils'

function Label({ className, ...props }: React.ComponentProps<typeof LabelPrimitive>) {
  return (
    <LabelPrimitive
      data-slot="label"
      className={cn(
        'flex items-center gap-2 text-xs leading-4 font-semibold text-text-primary select-none',
        'group-data-[disabled=true]:pointer-events-none group-data-[disabled=true]:text-text-disabled peer-disabled:text-text-disabled',
        className,
      )}
      {...props}
    />
  )
}

export { Label }
