// The "Appearance" settings section (Notion style): flat hairline-separated
// rows for Theme (System / Light / Dark) and live-synced flyout display
// defaults (Detailed / Compact layout and Left / Used percentage).

import { Checkmark16Regular, Desktop16Regular, WeatherMoon16Regular, WeatherSunny16Regular } from '@/components/fluent/icons'
import type { FlyoutMode, QuotaMetric } from '@/data/prefs'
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
    label: 'System',
    description: 'Matches Windows automatically.',
    icon: Desktop16Regular,
  },
  {
    id: 'light',
    label: 'Light',
    description: 'Crisp white paper surface.',
    icon: WeatherSunny16Regular,
  },
  {
    id: 'dark',
    label: 'Dark',
    description: 'Calm matte dark surface.',
    icon: WeatherMoon16Regular,
  },
]

export function Appearance({
  preference,
  resolved,
  onSelect,
  layout,
  metric,
  onLayoutChange,
  onMetricChange,
}: {
  preference: ThemePreference
  resolved: ResolvedTheme
  onSelect: (next: ThemePreference) => void
  layout: FlyoutMode
  metric: QuotaMetric
  onLayoutChange: (next: FlyoutMode) => void
  onMetricChange: (next: QuotaMetric) => void
}) {
  return (
    <section aria-labelledby="appearance-heading">
      <header className="border-b border-stroke pb-3.5">
        <h1 id="appearance-heading" className="text-base font-semibold tracking-[-0.01em] text-text-primary">
          Appearance
        </h1>
        <p className="mt-1 text-xs text-text-secondary">
          Customize how MaxTokens looks in both the tray flyout and this window.
        </p>
      </header>

      <div className="divide-y divide-stroke">
        {/* Theme picker */}
        <div className="py-4.5">
          <div className="flex items-baseline justify-between gap-2">
            <div>
              <h2 className="text-sm font-medium text-text-primary">Theme</h2>
              <p className="mt-0.5 text-xs text-text-secondary">Applies immediately across both windows.</p>
            </div>
            <span className="shrink-0 text-xs text-text-tertiary">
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
                    'flex cursor-default flex-col rounded-lg border p-2.5 text-left transition-[background-color,border-color] duration-100',
                    selected
                      ? 'border-primary bg-brand-tint/45'
                      : 'border-stroke bg-surface hover:border-stroke-strong hover:bg-subtle-hover',
                  )}
                >
                  <ThemeSwatch mode={option.id} />
                  <div className="mt-2 flex items-center gap-1.5">
                    <Icon className={cn('size-3.5 shrink-0', selected ? 'text-primary' : 'text-text-secondary')} />
                    <span className="truncate text-xs font-medium text-text-primary">{option.label}</span>
                    {selected && <Checkmark16Regular className="ml-auto size-3.5 shrink-0 text-primary" />}
                  </div>
                  <p className="mt-0.5 text-[11px] leading-3.5 text-text-secondary">{option.description}</p>
                </button>
              )
            })}
          </div>
        </div>

        {/* Default flyout layout */}
        <div className="flex items-center justify-between gap-4 py-4">
          <div className="min-w-0">
            <h2 className="text-sm font-medium text-text-primary">Flyout layout</h2>
            <p className="mt-0.5 text-xs text-text-secondary">
              Show every quota window at once, or a compact list you click into.
            </p>
          </div>
          <SegmentedControl
            label="Flyout layout"
            value={layout}
            options={[
              { value: 'detailed', label: 'Detailed' },
              { value: 'compact', label: 'Compact' },
            ]}
            onChange={onLayoutChange}
          />
        </div>

        {/* Default quota percentage */}
        <div className="flex items-center justify-between gap-4 py-4">
          <div className="min-w-0">
            <h2 className="text-sm font-medium text-text-primary">Quota percentage</h2>
            <p className="mt-0.5 text-xs text-text-secondary">
              Show allowance remaining or percentage used. Also toggleable in the flyout.
            </p>
          </div>
          <SegmentedControl
            label="Quota percentage"
            value={metric}
            options={[
              { value: 'left', label: 'Left' },
              { value: 'used', label: 'Used' },
            ]}
            onChange={onMetricChange}
          />
        </div>
      </div>
    </section>
  )
}

function SegmentedControl<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: Array<{ value: T; label: string }>
  onChange: (next: T) => void
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="inline-grid shrink-0 grid-cols-2 rounded-lg border border-stroke bg-surface p-0.5"
    >
      {options.map((opt) => {
        const active = value === opt.value
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(opt.value)}
            className={cn(
              'h-6.5 cursor-default rounded-[6px] px-2.5 text-xs transition-colors duration-100',
              active ? 'bg-segment-active font-medium text-text-primary' : 'text-text-secondary hover:text-text-primary',
            )}
          >
            {opt.label}
          </button>
        )
      })}
    </div>
  )
}

/** Miniature visual preview swatch of the Notion-styled flyout in Light, Dark, or split System mode. */
function ThemeSwatch({ mode }: { mode: ThemePreference }) {
  if (mode === 'system') {
    return (
      <div className="grid h-11 w-full grid-cols-2 overflow-hidden rounded-md border border-stroke-strong">
        <div className="flex flex-col justify-center gap-1.5 bg-[#ffffff] p-2">
          <div className="h-1.5 w-3/4 rounded-full bg-[#37352f]/70" />
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#efefed]">
            <div className="h-full w-3/4 rounded-full bg-[#0f9d68]" />
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#efefed]">
            <div className="h-full w-1/2 rounded-full bg-[#0f9d68]" />
          </div>
        </div>
        <div className="flex flex-col justify-center gap-1.5 bg-[#191919] p-2">
          <div className="h-1.5 w-3/4 rounded-full bg-[#ebebea]/75" />
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#2c2c2c]">
            <div className="h-full w-3/4 rounded-full bg-[#2ea06e]" />
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#2c2c2c]">
            <div className="h-full w-1/2 rounded-full bg-[#2ea06e]" />
          </div>
        </div>
      </div>
    )
  }
  const dark = mode === 'dark'
  return (
    <div
      className={cn(
        'flex h-11 w-full flex-col justify-center gap-1.5 overflow-hidden rounded-md border border-stroke-strong px-2.5 py-2',
        dark ? 'bg-[#191919]' : 'bg-[#ffffff]',
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className={cn('h-1.5 w-1/2 rounded-full', dark ? 'bg-[#ebebea]/75' : 'bg-[#37352f]/75')} />
        <div className={cn('h-1.5 w-4 rounded-full', dark ? 'bg-[#9b9a97]/60' : 'bg-[#9b9a97]/60')} />
      </div>
      <div className={cn('h-1.5 w-full overflow-hidden rounded-full', dark ? 'bg-[#2c2c2c]' : 'bg-[#efefed]')}>
        <div className={cn('h-full w-2/3 rounded-full', dark ? 'bg-[#2ea06e]' : 'bg-[#0f9d68]')} />
      </div>
      <div className={cn('h-1.5 w-full overflow-hidden rounded-full', dark ? 'bg-[#2c2c2c]' : 'bg-[#efefed]')}>
        <div className={cn('h-full w-2/5 rounded-full', dark ? 'bg-[#2ea06e]' : 'bg-[#0f9d68]')} />
      </div>
    </div>
  )
}
