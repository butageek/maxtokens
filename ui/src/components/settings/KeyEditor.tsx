// One provider's Notion-style settings block: flat hairline-separated row
// with provider icon, status pill, masked key input, Test / Save / Remove
// controls, and inline outcome callout.

import { useState, type FormEvent } from 'react'

import { ProviderIcon } from '@/components/flyout/ProviderIcon'
import { Hint } from '@/components/fluent/hint'
import { Delete16Regular, Eye16Regular, EyeOff16Regular, Info16Regular } from '@/components/fluent/icons'
import { MessageBar } from '@/components/fluent/message-bar'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { AppActions } from '@/data/source'
import type { KeyInfo } from '@/ipc'

type Busy = 'test' | 'save' | 'remove' | null
type Outcome = { ok: boolean; text: string }

export function KeyEditor({ info, actions }: { info: KeyInfo; actions: AppActions }) {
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
    <section className="py-4.5" aria-label={info.name}>
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-2.5">
          <ProviderIcon provider={info.provider} name={info.name} size="md" className="mt-0.5" />
          <div className="min-w-0">
            <h2 className="truncate text-sm font-semibold text-text-primary">{info.name}</h2>
            <p className="mt-0.5 text-xs text-text-secondary">{info.hint}</p>
          </div>
        </div>
        {info.from_env ? (
          <Hint text={`${info.key_var} is set`}>
            <Badge variant="tint">Environment</Badge>
          </Hint>
        ) : info.stored ? (
          <Badge variant="success">Saved</Badge>
        ) : (
          <Badge variant="subtle">Not set</Badge>
        )}
      </div>

      {info.from_env ? (
        <MessageBar intent="info" icon={<Info16Regular className="mt-px size-4 text-text-secondary" />} className="mt-3">
          <code className="font-mono font-medium text-text-primary">{info.key_var}</code> is set in the environment and takes precedence. Unset it to use a key saved here.
        </MessageBar>
      ) : (
        <form onSubmit={save} className="mt-3 flex flex-col gap-2.5">
          <div className="relative">
            <Input
              id={`key-${info.provider}`}
              aria-label={`${info.name} API key`}
              type={show ? 'text' : 'password'}
              className="pr-8 font-mono text-xs"
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={info.stored ? 'Saved — paste a key to replace it' : 'Paste your API key'}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              disabled={disabled}
            />
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="transparent"
                  size="icon-sm"
                  className="absolute top-1 right-1"
                  onClick={() => setShow(!show)}
                  aria-label={show ? 'Hide key' : 'Show key'}
                  aria-pressed={show}
                  tabIndex={-1}
                >
                  {show ? <EyeOff16Regular /> : <Eye16Regular />}
                </Button>
              </TooltipTrigger>
              <TooltipContent side="top">{show ? 'Hide key' : 'Show key'}</TooltipContent>
            </Tooltip>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button onClick={test} disabled={!canTest}>
              {busy === 'test' ? 'Testing…' : 'Test'}
            </Button>
            <Button variant="primary" type="submit" disabled={disabled || value.trim().length === 0}>
              {busy === 'save' ? 'Saving…' : info.stored ? 'Replace key' : 'Save'}
            </Button>
            {info.stored && (
              <Button variant="danger" onClick={remove} disabled={disabled} className="ml-auto">
                <Delete16Regular />
                {busy === 'remove' ? 'Removing…' : 'Remove'}
              </Button>
            )}
          </div>
        </form>
      )}

      {outcome && (
        <MessageBar intent={outcome.ok ? 'success' : 'danger'} className="mt-3">
          {outcome.text}
        </MessageBar>
      )}
    </section>
  )
}
