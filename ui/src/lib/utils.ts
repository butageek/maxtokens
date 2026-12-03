// shadcn/ui's `cn`: `clsx` for the conditionals, `tailwind-merge` so a later
// class wins over an earlier, conflicting one (the last `className` is the
// caller's).
import { clsx, type ClassValue } from 'clsx'
import { twMerge } from 'tailwind-merge'

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs))
}
