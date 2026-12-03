// One provider's key, a block inside the Providers card: where to get one,
// paste / show / hide, Test (one request, nothing saved), Save, Remove.
// Disabled — with a notice — while the provider's environment variable is
// set, since it wins.

import { useState, type FormEvent } from 'react'

import { Hint } from '@/components/fluent/hint'
import { MessageBar } from '@/components/fluent/message-bar'
import { Delete16Regular, Eye16Regular, EyeOff16Regular } from '@/components/fluent/icons'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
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
    <section className="px-4 pt-3 pb-3.5" aria-label={info.name}>
      <div className="flex h-5 items-center gap-2">
        <h3 className="truncate text-sm font-semibold">{info.name}</h3>
        {info.from_env ? (
          <Hint text={`${info.key_var} is set`}>
            <Badge variant="tint">environment</Badge>
          </Hint>
        ) : info.stored ? (
          <Badge variant="success">saved</Badge>
        ) : (
          <Badge variant="subtle">not set</Badge>
        )}
      </div>
      <p className="mt-1 text-xs text-text-secondary">{info.hint}</p>

      {info.from_env ? (
        <MessageBar intent="accent" className="mt-2.5">
          <code className="font-mono">{info.key_var}</code> is set in the environment and takes precedence. Unset it to use a key saved here.
        </MessageBar>
      ) : (
        <form onSubmit={save}>
          <div className="mt-2.5 flex items-center gap-2">
            <Label htmlFor={`key-${info.provider}`} className="w-13 shrink-0">
              API key
            </Label>
            <div className="relative min-w-0 flex-1">
              <Input
                id={`key-${info.provider}`}
                type={show ? 'text' : 'password'}
                className="pr-7 font-mono"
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
            <Button onClick={test} disabled={!canTest}>
              {busy === 'test' ? 'Testing…' : 'Test'}
            </Button>
          </div>
          <div className="mt-1.5 flex items-center gap-1.5 pl-[60px]">
            <Button variant="primary" type="submit" disabled={disabled || value.trim().length === 0}>
              {busy === 'save' ? 'Saving…' : info.stored ? 'Replace key' : 'Save'}
            </Button>
            {info.stored && (
              <Button onClick={remove} disabled={disabled}>
                <Delete16Regular />
                {busy === 'remove' ? 'Removing…' : 'Remove'}
              </Button>
            )}
          </div>
        </form>
      )}

      {outcome && (
        <MessageBar intent={outcome.ok ? 'success' : 'danger'} className="mt-2.5">
          {outcome.text}
        </MessageBar>
      )}
    </section>
  )
}
