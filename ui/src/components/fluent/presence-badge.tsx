// The Fluent 2 presence badge (the status dot Teams puts on an avatar),
// bare: a 6 px disc in a status colour — Fluent's "tiny" size; the extra-
// small 8 px one is `size="sm"`. The colour is the status "background 3" step
// of the theme, so it stays legible on both surfaces.

import type { ComponentProps } from 'react'

import { cn } from '@/lib/utils'

export type Presence = 'ok' | 'caution' | 'danger' | 'neutral'

const COLOR: Record<Presence, string> = {
  ok: 'bg-success',
  caution: 'bg-caution',
  danger: 'bg-danger',
  neutral: 'bg-dot-neutral',
}

export function PresenceBadge({
  status,
  pulse = false,
  size = 'xs',
  className,
  ...props
}: ComponentProps<'span'> & { status: Presence; pulse?: boolean; size?: 'xs' | 'sm' }) {
  return (
    <span
      aria-hidden="true"
      data-slot="presence-badge"
      data-status={status}
      className={cn('inline-block shrink-0 rounded-full', size === 'xs' ? 'size-1.5' : 'size-2', COLOR[status], pulse && 'motion-safe:animate-pulse', className)}
      {...props}
    />
  )
}
