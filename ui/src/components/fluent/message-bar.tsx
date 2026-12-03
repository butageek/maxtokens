// The Fluent 2 message bar (an inline alert, WinUI's InfoBar): a tinted
// surface with a 1 px border in the intent's colour and the intent's icon.
// `info` is the neutral grey one; `accent` carries the brand tint (an update
// prompt); `success`, `caution` and `danger` use the status colours. Actions
// (buttons, links) wrap under the text. Fluent announces an error or a
// warning assertively, the rest politely — hence the roles.

import type { ComponentProps, ReactNode } from 'react'
import { ArrowDownload16Regular, CheckmarkCircle16Regular, ErrorCircle16Regular, Info16Regular, Warning16Regular } from '@/components/fluent/icons'

import { cn } from '@/lib/utils'

export type MessageBarIntent = 'info' | 'accent' | 'success' | 'caution' | 'danger'

const INTENT: Record<MessageBarIntent, { box: string; icon: string }> = {
  info: { box: 'border-stroke-strong bg-surface-muted', icon: 'text-text-tertiary' },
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
        'grid grid-cols-[auto_1fr] items-start gap-x-1.5 gap-y-1.5 rounded-md border px-2 py-1.5 text-xs leading-4 text-text-primary',
        INTENT[intent].box,
        className,
      )}
      {...props}
    >
      {icon === undefined ? <Icon className={cn('mt-px size-4', INTENT[intent].icon)} /> : icon}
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
