// The "Providers" settings section (Notion style): hairline header with
// credential-store note, followed by clean flat hairline-separated rows.

import { Hint } from '@/components/fluent/hint'
import type { AppActions } from '@/data/source'
import type { KeysView } from '@/ipc'
import { KeyEditor } from './KeyEditor'

export function Providers({ keys, actions }: { keys: KeysView; actions: AppActions }) {
  const vars = keys.keys.map((k) => k.key_var)
  return (
    <section aria-labelledby="providers-heading">
      <header className="border-b border-stroke pb-3.5">
        <h1 id="providers-heading" className="text-base font-semibold tracking-[-0.01em] text-text-primary">
          Providers
        </h1>
        <p className="mt-1 text-xs leading-4.5 text-text-secondary">
          Keys are saved in{' '}
          <Hint text={keys.store}>
            <span className="font-medium text-text-primary underline decoration-stroke-accessible underline-offset-2">
              {keys.store}
            </span>
          </Hint>
          . Environment variables ({vars.join(', ')}) take precedence when set.
        </p>
      </header>
      <div className="divide-y divide-stroke">
        {keys.keys.map((info) => (
          <KeyEditor key={info.provider} info={info} actions={actions} />
        ))}
      </div>
    </section>
  )
}
