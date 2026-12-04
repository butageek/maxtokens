// The "Providers" settings page (Design 1): page title, credential-store note,
// and one elevated card per provider.

import { Hint } from '@/components/fluent/hint'
import type { AppActions } from '@/data/source'
import type { KeysView } from '@/ipc'
import { KeyEditor } from './KeyEditor'

export function Providers({ keys, actions }: { keys: KeysView; actions: AppActions }) {
  const vars = keys.keys.map((k) => k.key_var)
  return (
    <section aria-labelledby="providers-heading">
      <h1 id="providers-heading" className="text-2xl font-semibold tracking-tight text-text-primary">
        Providers
      </h1>
      <p className="mt-1 text-xs leading-4 text-text-secondary">
        Keys are stored in{' '}
        <Hint text={keys.store}>
          <span className="font-medium text-text-primary underline decoration-stroke-accessible underline-offset-2">{keys.store}</span>
        </Hint>
        . Environment variables ({vars.join(', ')}) take precedence when set.
      </p>
      <div className="mt-4 flex flex-col gap-3">
        {keys.keys.map((info) => (
          <KeyEditor key={info.provider} info={info} actions={actions} />
        ))}
      </div>
    </section>
  )
}
