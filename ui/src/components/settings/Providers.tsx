// The "Providers" section: where saved keys live, and a card with one block
// per provider (KeyEditor), hairlines between.

import { Hint } from '@/components/fluent/hint'
import { Separator } from '@/components/ui/separator'
import type { AppActions } from '@/data/source'
import type { KeysView } from '@/ipc'
import { KeyEditor } from './KeyEditor'

export function Providers({ keys, actions }: { keys: KeysView; actions: AppActions }) {
  const vars = keys.keys.map((k) => k.key_var)
  return (
    <section aria-labelledby="providers-heading">
      <h2 id="providers-heading" className="text-lg font-semibold">
        Providers
      </h2>
      <p className="mt-0.5 text-xs text-text-secondary">
        One API key per plan, kept in the{' '}
        <Hint text={keys.store}>
          <span className="text-text-primary underline decoration-stroke-accessible underline-offset-2">{keys.store}</span>
        </Hint>
        . The {vars.join(' / ')} environment variables win when they are set.
      </p>
      <div className="mt-3 overflow-hidden rounded-lg border border-stroke bg-surface-card">
        {keys.keys.map((info, i) => (
          <div key={info.provider}>
            {i > 0 && <Separator />}
            <KeyEditor info={info} actions={actions} />
          </div>
        ))}
      </div>
    </section>
  )
}
