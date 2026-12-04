// The "Appearance" section: choose System default, Light, or Dark theme.
// Changes apply immediately to both the settings window (including its native
// Windows 11 title bar) and the tray flyout.

import { Checkmark16Regular, Desktop16Regular, WeatherMoon16Regular, WeatherSunny16Regular } from '@/components/fluent/icons'
import type { ResolvedTheme, ThemePreference } from '@/data/theme'
import { cn } from '@/lib/utils'

interface ThemeOption {
  id: ThemePreference
  label: string
  description: string
  icon: typeof Desktop16Regular
}

const OPTIONS: ThemeOption[] = [
  {
    id: 'system',
    label: 'System default',
    description: 'Matches your Windows app theme automatically.',
    icon: Desktop16Regular,
  },
  {
    id: 'light',
    label: 'Light',
    description: 'Bright Fluent 2 Mica surfaces with high contrast.',
    icon: WeatherSunny16Regular,
  },
  {
    id: 'dark',
    label: 'Dark',
    description: 'Low-glare dark Mica surfaces for night coding.',
    icon: WeatherMoon16Regular,
  },
]

export function Appearance({
  preference,
  resolved,
  onSelect,
}: {
  preference: ThemePreference
  resolved: ResolvedTheme
  onSelect: (next: ThemePreference) => void
}) {
  return (
    <section aria-labelledby="appearance-heading">
      <h1 id="appearance-heading" className="text-2xl font-semibold tracking-tight text-text-primary">
        Appearance
      </h1>
      <p className="mt-1 text-xs text-text-secondary">
        Choose how MaxTokens looks in both the tray flyout and this settings window.
      </p>

      <div className="mt-4 rounded-lg border border-stroke bg-surface-card p-4 shadow-card">
        <div className="flex items-baseline justify-between gap-2">
          <h2 className="text-sm font-semibold text-text-primary">App theme</h2>
          <span className="text-xs text-text-tertiary">
            Active: {resolved === 'dark' ? 'Dark' : 'Light'}
            {preference === 'system' ? ' (System)' : ''}
          </span>
        </div>

        <div className="mt-3 grid grid-cols-3 gap-2.5" role="radiogroup" aria-label="App theme">
          {OPTIONS.map((option) => {
            const Icon = option.icon
            const selected = preference === option.id
            return (
              <button
                key={option.id}
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => onSelect(option.id)}
                className={cn(
                  'group flex cursor-default flex-col rounded-lg border p-2.5 text-left transition-[background-color,border-color] duration-100',
                  selected
                    ? 'border-primary bg-brand-tint/60'
                    : 'border-stroke bg-shell/60 hover:border-stroke-strong hover:bg-subtle-hover',
                )}
              >
                <ThemeSwatch mode={option.id} />
                <div className="mt-2.5 flex items-center gap-1.5">
                  <Icon className={cn('size-4 shrink-0', selected ? 'text-primary' : 'text-text-secondary')} />
                  <span className="truncate text-xs font-semibold text-text-primary">{option.label}</span>
                  {selected && <Checkmark16Regular className="ml-auto size-3.5 shrink-0 text-primary" />}
                </div>
                <p className="mt-1 text-[11px] leading-3.5 text-text-secondary">{option.description}</p>
              </button>
            )
          })}
        </div>
      </div>
    </section>
  )
}

/** Miniature visual preview swatch of the flyout in Light, Dark, or split System mode. */
function ThemeSwatch({ mode }: { mode: ThemePreference }) {
  if (mode === 'system') {
    return (
      <div className="grid h-12 w-full grid-cols-2 overflow-hidden rounded-md border border-stroke-strong">
        <div className="flex flex-col justify-center gap-1.5 bg-[#f3f3f3] p-2">
          <div className="h-2 w-4/5 rounded-sm bg-white shadow-xs" />
          <div className="h-1.5 w-full rounded-full bg-[#0f6cbd]" />
          <div className="h-1.5 w-2/3 rounded-full bg-[#d8dce2]" />
        </div>
        <div className="flex flex-col justify-center gap-1.5 bg-[#202020] p-2">
          <div className="h-2 w-4/5 rounded-sm bg-[#2b2b2b]" />
          <div className="h-1.5 w-full rounded-full bg-[#3b9ef5]" />
          <div className="h-1.5 w-2/3 rounded-full bg-[#3b3b3b]" />
        </div>
      </div>
    )
  }
  const dark = mode === 'dark'
  return (
    <div
      className={cn(
        'flex h-12 w-full flex-col justify-center gap-1.5 overflow-hidden rounded-md border border-stroke-strong p-2',
        dark ? 'bg-[#202020]' : 'bg-[#f3f3f3]',
      )}
    >
      <div className={cn('flex items-center gap-1.5 rounded-sm px-1.5 py-1', dark ? 'bg-[#2b2b2b]' : 'bg-white')}>
        <span className="size-1.5 rounded-full bg-[#54b054]" />
        <div className={cn('h-1.5 flex-1 rounded-full', dark ? 'bg-[#3b9ef5]' : 'bg-[#0f6cbd]')} />
      </div>
      <div className="flex gap-1.5 px-1">
        <div className={cn('h-1.5 w-2/3 rounded-full', dark ? 'bg-[#3b9ef5]/70' : 'bg-[#0f6cbd]/70')} />
        <div className={cn('h-1.5 w-1/3 rounded-full', dark ? 'bg-[#3b3b3b]' : 'bg-[#dfe3e8]')} />
      </div>
    </div>
  )
}
