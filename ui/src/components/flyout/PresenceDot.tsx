// A provider's status dot (`lib/format.ts` `dotStatus`): green when up to
// date, orange for attention, red for an error, grey and pulsing until the
// first reading — with the status in words as its tooltip.

import { Hint } from '@/components/fluent/hint'
import { PresenceBadge, type Presence } from '@/components/fluent/presence-badge'
import { DOT_LABEL, dotStatus, type DotStatus } from '@/lib/format'
import type { Usage } from '@/types'

const PRESENCE: Record<DotStatus, Presence> = {
  ok: 'ok',
  warn: 'caution',
  error: 'danger',
  waiting: 'neutral',
}

export function PresenceDot({ usage, now, className }: { usage: Usage; now: number; className?: string }) {
  const status = dotStatus(usage, now)
  return (
    <Hint text={`${usage.name}: ${DOT_LABEL[status]}`}>
      <PresenceBadge status={PRESENCE[status]} pulse={status === 'waiting'} size="sm" className={className} />
    </Hint>
  )
}
