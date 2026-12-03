import { forwardRef, useState, type FormEvent, type ReactNode } from 'react'
import type { AppActions } from '../data/source'
import type { KeyInfo, KeysView, UpdateView } from '../ipc'
import { AlertIcon, ArrowLeftIcon, CheckIcon, ExternalLinkIcon, EyeIcon, EyeOffIcon, TrashIcon } from './icons'
import { IconButton } from './IconButton'

/** Settings as a slide-over inside the flyout: it covers the readings when
 * `open` and slides out to the right otherwise. Always laid out, so its
 * content height (`ref`, the padded column under the header — the flyout
 * adds the header's 36 px, see data/flyout.ts) is known before it opens and
 * the flyout grows for it. Same key paste / test / save flow as before. */
export const Settings = forwardRef<HTMLDivElement, SettingsProps>(function Settings({ open, onBack, keys, update, actions }, ref) {
  return (
    <div
      className={`absolute inset-0 z-10 flex flex-col bg-white transition-transform duration-200 ease-out dark:bg-slate-900 ${
        open ? 'translate-x-0' : 'translate-x-full'
      }`}
      role="dialog"
      aria-label="Settings"
      aria-hidden={!open}
      inert={!open}
    >
      <header className="flex h-9 shrink-0 items-center gap-1 pr-3 pl-1.5">
        <IconButton label="Back" onPress={onBack}>
          <ArrowLeftIcon />
        </IconButton>
        <h1 className="text-[13px] font-medium">Settings</h1>
      </header>
      <div className="flex-1 overflow-y-auto">
        <div ref={ref} data-settings-content className="divide-y divide-slate-200/90 px-3 pb-3 dark:divide-slate-700/70">
          <section aria-labelledby="keys-heading" className="pt-1.5 pb-1">
            <h2 id="keys-heading" className="section-label mb-0.5">
              API keys
            </h2>
            {keys.keys.map((info) => (
              <KeyEditor key={info.provider} info={info} actions={actions} />
            ))}
            <p className="mt-1 text-[11px] text-slate-400 dark:text-slate-500">
              Saved keys are kept in the {keys.store}; environment variables ({keys.keys.map((k) => k.key_var).join(', ')}) take precedence
              when set.
            </p>
          </section>
          <section aria-labelledby="updates-heading" className="py-1.5">
            <h2 id="updates-heading" className="section-label mb-1">
              Updates
            </h2>
            <Updates update={update} actions={actions} />
          </section>
        </div>
      </div>
    </div>
  )
})

interface SettingsProps {
  open: boolean
  onBack: () => void
  keys: KeysView
  update: UpdateView | null
  actions: AppActions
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
    <div className="py-1">
      <div className="flex items-center gap-2">
        <h3 className="text-[13px] font-medium">{info.name}</h3>
        {info.from_env ? (
          <span className="chip chip-env" title={`${info.key_var} is set`}>
            environment
          </span>
        ) : info.stored ? (
          <span className="chip chip-ok">saved</span>
        ) : (
          <span className="text-[11px] text-slate-400 dark:text-slate-500">not set</span>
        )}
      </div>
      <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">{info.hint}</p>

      {info.from_env ? (
        <p className="mt-1.5 text-xs text-slate-500 dark:text-slate-400">
          <code className="font-mono text-[11px]">{info.key_var}</code> is set in the environment and takes precedence. Unset it to use a key
          saved here.
        </p>
      ) : (
        <form onSubmit={save}>
          <div className="mt-1 flex items-center gap-1.5">
            <div className="relative flex-1">
              <input
                type={show ? 'text' : 'password'}
                className="input pr-8"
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
                className="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-slate-400 hover:text-slate-800 dark:text-slate-500 dark:hover:text-slate-100"
                onClick={() => setShow(!show)}
                aria-label={show ? 'Hide key' : 'Show key'}
                title={show ? 'Hide key' : 'Show key'}
                tabIndex={-1}
              >
                {show ? <EyeOffIcon className="h-3.5 w-3.5" /> : <EyeIcon className="h-3.5 w-3.5" />}
              </button>
            </div>
            <button type="button" className="btn" onClick={test} disabled={!canTest}>
              {busy === 'test' ? 'Testing…' : 'Test'}
            </button>
          </div>
          <div className="mt-1 flex items-center gap-1.5">
            <button type="submit" className="btn-primary" disabled={disabled || value.trim().length === 0}>
              {busy === 'save' ? 'Saving…' : info.stored ? 'Replace key' : 'Save'}
            </button>
            {info.stored && (
              <button type="button" className="btn" onClick={remove} disabled={disabled}>
                <TrashIcon className="h-3.5 w-3.5" />
                {busy === 'remove' ? 'Removing…' : 'Remove'}
              </button>
            )}
          </div>
        </form>
      )}

      {outcome && (
        <p
          role="status"
          className={`mt-1.5 flex items-start gap-1.5 text-xs leading-snug wrap-anywhere select-text ${
            outcome.ok ? 'text-emerald-700 dark:text-emerald-400' : 'text-rose-700 dark:text-rose-400'
          }`}
        >
          {outcome.ok ? <CheckIcon className="mt-px h-3.5 w-3.5 shrink-0" /> : <AlertIcon className="mt-px h-3.5 w-3.5 shrink-0" />}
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
    <div>
      <div className="text-[13px] font-medium">Version {update?.current ?? '…'}</div>
      <Status update={update} />
      <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
        {update?.install && (
          <button type="button" className="btn-primary" onClick={install} disabled={working || !update.install[1]}>
            {busy === 'install' ? 'Starting…' : update.install[0]}
          </button>
        )}
        <button type="button" className="btn" onClick={check} disabled={working}>
          {update?.state === 'checking' ? 'Checking…' : 'Check for updates'}
        </button>
        <button type="button" className="btn-link" onClick={() => void actions.openReleasesPage()}>
          Releases page
          <ExternalLinkIcon className="h-3 w-3" />
        </button>
      </div>
      {error && (
        <p role="alert" className="mt-1.5 text-[11px] wrap-anywhere text-rose-700 select-text dark:text-rose-400">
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
      className={`text-[11px] leading-snug ${
        update?.state === 'available' ? 'text-emerald-700 dark:text-emerald-400' : update?.state === 'failed' || update?.state === 'install_failed' ? 'text-rose-700 dark:text-rose-400' : 'text-slate-400 dark:text-slate-500'
      }`}
    >
      {content}
    </p>
  )
}
