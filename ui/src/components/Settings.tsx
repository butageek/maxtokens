import { useState, type FormEvent, type ReactNode } from 'react'
import type { AppActions } from '../data/source'
import type { KeyInfo, KeysView, UpdateView } from '../ipc'
import { AlertIcon, CheckIcon, ExternalLinkIcon, EyeIcon, EyeOffIcon, TrashIcon } from './icons'

/** The settings view: API keys per provider, then updates. */
export function Settings({
  keys,
  update,
  actions,
}: {
  keys: KeysView
  update: UpdateView | null
  actions: AppActions
}) {
  return (
    <div className="flex flex-1 flex-col gap-6 overflow-y-auto p-4">
      <section aria-labelledby="keys-heading">
        <h2 id="keys-heading" className="section-title mb-2">
          API keys
        </h2>
        <div className="flex flex-col gap-4">
          {keys.keys.map((info) => (
            <KeyEditor key={info.provider} info={info} actions={actions} />
          ))}
        </div>
        <p className="mt-2 text-xs text-slate-500 dark:text-slate-400">
          Saved keys are kept in the {keys.store}; environment variables (
          {keys.keys.map((k) => k.key_var).join(', ')}) take precedence when set.
        </p>
      </section>
      <section aria-labelledby="updates-heading">
        <h2 id="updates-heading" className="section-title mb-2">
          Updates
        </h2>
        <Updates update={update} actions={actions} />
      </section>
    </div>
  )
}

type Busy = 'test' | 'save' | 'remove' | null
type Outcome = { ok: boolean; text: string }

/** One provider's key: paste, show/hide, Test, Save, Remove. Disabled (with a
 * note) while the provider's environment variable is set, since it wins. */
function KeyEditor({ info, actions }: { info: KeyInfo; actions: AppActions }) {
  const [value, setValue] = useState('')
  const [show, setShow] = useState(false)
  const [busy, setBusy] = useState<Busy>(null)
  const [outcome, setOutcome] = useState<Outcome | null>(null)
  const disabled = info.from_env || busy !== null
  const canTest = !disabled && (value.trim().length > 0 || info.stored)

  const run = async (which: Exclude<Busy, null>, work: () => Promise<Outcome | null>) => {
    setBusy(which)
    setOutcome(null)
    try {
      setOutcome(await work())
    } catch (e) {
      setOutcome({ ok: false, text: e instanceof Error ? e.message : String(e) })
    } finally {
      setBusy(null)
    }
  }

  const test = () =>
    run('test', async () => {
      const r = await actions.testKey(info.provider, value)
      return r.error ? { ok: false, text: r.error } : { ok: true, text: r.summary ?? 'OK' }
    })

  const save = (e: FormEvent) => {
    e.preventDefault()
    return run('save', async () => {
      await actions.setKey(info.provider, value)
      setValue('')
      return { ok: true, text: 'Saved. The first reading is on its way.' }
    })
  }

  const remove = () =>
    run('remove', async () => {
      await actions.removeKey(info.provider)
      return { ok: true, text: 'Key removed.' }
    })

  return (
    <div className="card p-4">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-sm font-semibold">{info.name}</h3>
        {info.from_env ? (
          <span className="badge" title={`${info.key_var} is set`}>
            environment
          </span>
        ) : info.stored ? (
          <span className="badge badge-ok">saved</span>
        ) : (
          <span className="text-xs text-slate-500 dark:text-slate-400">not set</span>
        )}
      </div>
      <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">{info.hint}</p>

      {info.from_env ? (
        <p className="mt-3 text-sm text-slate-600 dark:text-slate-400">
          <code className="font-mono text-xs">{info.key_var}</code> is set in the environment and takes precedence. Unset it to use a key saved
          here.
        </p>
      ) : (
        <form onSubmit={save}>
          <div className="mt-3 flex items-center gap-2">
            <div className="relative flex-1">
              <input
                type={show ? 'text' : 'password'}
                className="input pr-10 font-mono"
                value={value}
                onChange={(e) => setValue(e.target.value)}
                placeholder={info.stored ? 'Saved — paste to replace' : 'Paste your API key'}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                disabled={disabled}
                aria-label={`${info.name} API key`}
              />
              <button
                type="button"
                className="absolute inset-y-0 right-0 flex w-10 items-center justify-center text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100"
                onClick={() => setShow(!show)}
                aria-label={show ? 'Hide key' : 'Show key'}
                title={show ? 'Hide key' : 'Show key'}
                tabIndex={-1}
              >
                {show ? <EyeOffIcon /> : <EyeIcon />}
              </button>
            </div>
            <button type="button" className="btn" onClick={test} disabled={!canTest}>
              {busy === 'test' ? 'Testing…' : 'Test'}
            </button>
          </div>
          <div className="mt-3 flex items-center gap-2">
            <button type="submit" className="btn-primary" disabled={disabled || value.trim().length === 0}>
              {busy === 'save' ? 'Saving…' : info.stored ? 'Replace key' : 'Save'}
            </button>
            {info.stored && (
              <button type="button" className="btn" onClick={remove} disabled={disabled}>
                <TrashIcon />
                {busy === 'remove' ? 'Removing…' : 'Remove'}
              </button>
            )}
          </div>
        </form>
      )}

      {outcome && (
        <p
          role="status"
          className={`mt-3 flex items-start gap-2 text-sm wrap-anywhere select-text ${
            outcome.ok ? 'text-emerald-700 dark:text-emerald-400' : 'text-rose-700 dark:text-rose-400'
          }`}
        >
          {outcome.ok ? <CheckIcon className="mt-0.5 h-4 w-4 shrink-0" /> : <AlertIcon className="mt-0.5 h-4 w-4 shrink-0" />}
          <span>{outcome.text}</span>
        </p>
      )}
    </div>
  )
}

function Updates({ update, actions }: { update: UpdateView | null; actions: AppActions }) {
  const [busy, setBusy] = useState<'check' | 'install' | null>(null)
  const [error, setError] = useState<string | null>(null)
  const working = update?.state === 'checking' || update?.state === 'installing' || busy !== null

  const check = async () => {
    setBusy('check')
    try {
      await actions.checkForUpdates()
    } finally {
      setTimeout(() => setBusy(null), 1500)
    }
  }
  const install = async () => {
    setBusy('install')
    setError(null)
    try {
      await actions.installUpdate()
      // The installer stops and relaunches this app; if we are still here
      // a moment later, it did not get that far (the state event says why).
      setTimeout(() => setBusy(null), 3000)
    } catch (e) {
      setBusy(null)
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <div className="card p-4">
      <div className="text-sm font-semibold">Version {update?.current ?? '…'}</div>
      <Status update={update} />
      <div className="mt-3 flex flex-wrap items-center gap-2">
        {update?.install && (
          <button type="button" className="btn-primary" onClick={install} disabled={working || !update.install[1]}>
            {busy === 'install' ? 'Starting…' : update.install[0]}
          </button>
        )}
        <button type="button" className="btn" onClick={check} disabled={working}>
          {update?.state === 'checking' ? 'Checking…' : 'Check for updates'}
        </button>
        <button
          type="button"
          className="inline-flex h-10 items-center gap-1 rounded-md px-2 text-xs text-slate-600 underline-offset-2 hover:underline dark:text-slate-400"
          onClick={() => void actions.openReleasesPage()}
        >
          Releases page
          <ExternalLinkIcon className="h-3.5 w-3.5" />
        </button>
      </div>
      {error && (
        <p role="alert" className="mt-3 text-xs wrap-anywhere text-rose-700 select-text dark:text-rose-400">
          {error}
        </p>
      )}
    </div>
  )
}

function Status({ update }: { update: UpdateView | null }) {
  let content: ReactNode
  if (!update || update.state === 'unknown') content = 'Checked automatically at startup.'
  else if (update.state === 'failed') content = update.status ?? 'The check failed.'
  else if (update.state === 'install_failed') content = update.status ?? 'The update did not complete.'
  else content = update.status ?? ''
  return (
    <p
      className={`text-xs ${update?.state === 'available' ? 'text-emerald-700 dark:text-emerald-400' : update?.state === 'failed' || update?.state === 'install_failed' ? 'text-rose-700 dark:text-rose-400' : 'text-slate-500 dark:text-slate-400'}`}
    >
      {content}
    </p>
  )
}
