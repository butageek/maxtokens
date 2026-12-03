// A tooltip around any element, only when there is something to say: the
// Fluent way to carry a secondary explanation (what a `title` did before).

import type { ReactElement } from 'react'

import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

export function Hint({ text, children, side }: { text: string | null | undefined; children: ReactElement; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  if (!text) return children
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent side={side}>{text}</TooltipContent>
    </Tooltip>
  )
}
