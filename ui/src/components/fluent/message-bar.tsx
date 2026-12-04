// Notion-style inline callout bar: soft tinted surface, hairline border, and
// an intent icon. Announces errors and warnings assertively, the rest politely.

import type { ComponentProps, ReactNode } from 'react'
import { ArrowDownload16Regular, CheckmarkCircle16Regular, ErrorCircle16Regular, Info16Regular, Warning16Regular } from '@/components/fluent/icons'

import { cn } from '@/lib/utils'

export type MessageBarIntent = 'info' | 'accent' | 'success' | 'caution' | 'danger'

const INTENT: Record<MessageBarIntent, { box: string; icon: string }> = {
  info: { box: 'border-stroke bg-surface-muted', icon: 'text-text-secondary' },
  accent: { box: 'border-brand-tint-hover bg-brand-tint', icon: 'text-primary' },
  success: { box: 'border-success-border bg-success-bg', icon: 'text-success-fg' },
  caution: { box: 'border-caution-border bg-caution-bg', icon: 'text-caution-fg' },
  danger: { box: 'border-danger-border bg-danger-bg', icon: 'text-danger-fg' },
}

const ICON: Record<MessageBarIntent, typeof Info16Regular> = {
  info: Info16Regular,
  accent: ArrowDownload16Regular,
  success: CheckmarkCircle16Regular,
  caution: Warning16Regular,
  danger: ErrorCircle16Regular,
}

export function MessageBar({
  intent = 'info',
  icon,
  actions,
  role,
  className,
  children,
  ...props
}: ComponentProps<'div'> & { intent?: MessageBarIntent; icon?: ReactNode; actions?: ReactNode }) {
  const Icon = ICON[intent]
  return (
    <div
      role={role ?? (intent === 'danger' || intent === 'caution' ? 'alert' : 'status')}
      data-slot="message-bar"
      data-intent={intent}
      className={cn(
        'grid grid-cols-[auto_1fr] items-start gap-x-2 gap-y-1.5 rounded-lg border px-2.5 py-2 text-xs leading-4 text-text-primary',
        INTENT[intent].box,
        className,
      )}
      {...props}
    >
      {icon === undefined ? <Icon className={cn('mt-px size-4 shrink-0', INTENT[intent].icon)} /> : icon}
      <div data-slot="message-bar-body" className="min-w-0 wrap-anywhere select-text">
        {children}
      </div>
      {actions && (
        <div data-slot="message-bar-actions" className="col-start-2 flex flex-wrap items-center gap-1.5">
          {actions}
        </div>
      )}
    </div>
  )
}
