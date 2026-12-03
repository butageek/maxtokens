import type { ReactNode } from 'react'

/** A 28×28 icon button (header, input adornments). */
export function IconButton({
  label,
  onPress,
  pressed,
  disabled,
  children,
  className,
}: {
  label: string
  onPress: () => void
  pressed?: boolean
  disabled?: boolean
  children: ReactNode
  className?: string
}) {
  return (
    <button
      type="button"
      className={`inline-flex h-7 w-7 items-center justify-center rounded-md text-slate-500 hover:bg-slate-100 hover:text-slate-800 active:bg-slate-200 disabled:opacity-50 disabled:hover:bg-transparent dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100 dark:active:bg-slate-700 dark:disabled:hover:bg-transparent ${
        pressed ? 'bg-slate-100 text-slate-800 dark:bg-slate-800 dark:text-slate-100' : ''
      } ${className ?? ''}`}
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onPress}
    >
      {children}
    </button>
  )
}
