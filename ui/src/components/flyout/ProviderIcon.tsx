// Minimal Notion/Orca-style provider icon badges: monochrome geometric marks
// inside a crisp 22 px tile so each provider is recognizable at a glance
// without visual noise.

import type { DotStatus } from '@/lib/format'
import { cn } from '@/lib/utils'
import type { ProviderId } from '@/types'

const STATUS_DOT: Record<Exclude<DotStatus, 'ok'>, string> = {
  warn: 'bg-caution',
  error: 'bg-danger',
  waiting: 'bg-dot-neutral motion-safe:animate-pulse',
}

export function ProviderIcon({
  provider,
  name,
  status,
  size = 'sm',
  className,
}: {
  provider: ProviderId
  name: string
  /** Optional status indicator dot in the corner for warn / error / waiting states. */
  status?: DotStatus
  size?: 'sm' | 'md'
  className?: string
}) {
  const dim = size === 'md' ? 'size-7 rounded-md' : 'size-5.5 rounded-md'

  return (
    <span className={cn('relative inline-flex shrink-0 items-center justify-center', dim, className)} aria-hidden="true">
      {provider === 'zai' ? (
        <span className="flex size-full items-center justify-center rounded-[inherit] bg-text-primary text-surface">
          <svg viewBox="0 0 16 16" fill="none" className={size === 'md' ? 'size-4' : 'size-3.5'}>
            <path
              d="M4.25 4.5H11.75L4.5 11.5H11.75"
              stroke="currentColor"
              strokeWidth="1.9"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </span>
      ) : provider === 'opencode-go' ? (
        <span className="flex size-full items-center justify-center rounded-[inherit] border border-stroke-strong bg-surface-muted text-text-primary">
          <svg viewBox="0 0 16 16" fill="none" className={size === 'md' ? 'size-4' : 'size-3.5'}>
            <rect x="3" y="2.5" width="10" height="11" rx="1.6" stroke="currentColor" strokeOpacity="0.35" strokeWidth="1.2" />
            <rect x="5.5" y="6" width="5" height="5" rx="0.8" fill="currentColor" />
          </svg>
        </span>
      ) : (
        <span className="flex size-full items-center justify-center rounded-[inherit] border border-stroke-strong bg-surface-muted text-[11px] font-semibold text-text-primary">
          {name.trim().charAt(0).toUpperCase() || '?'}
        </span>
      )}
      {status && status !== 'ok' && (
        <span
          className={cn(
            'absolute -right-0.5 -bottom-0.5 size-2 rounded-full ring-2 ring-surface',
            STATUS_DOT[status],
          )}
        />
      )}
    </span>
  )
}
