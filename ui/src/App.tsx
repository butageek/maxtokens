import { useUsage } from './data/source'
import { ProviderCard } from './components/ProviderCard'
import { summarize } from './lib/format'

/** The whole panel: one card per provider, newest state on top. */
export default function App() {
  const { usage, now, source } = useUsage()
  return (
    <main className="flex h-full flex-col bg-slate-100 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      <header className="flex items-baseline justify-between px-4 pt-3 pb-2">
        <h1 className="text-base font-semibold tracking-tight">MaxTokens</h1>
        <span className="text-[11px] text-slate-500 dark:text-slate-400" title={usage.map(summarize).join('\n')}>
          {source === 'mock' ? 'demo data' : usage.length === 0 ? 'no providers' : 'live'}
        </span>
      </header>

      {usage.length === 0 ? (
        <div className="px-4 py-6 text-center text-[12px] text-slate-500 dark:text-slate-400">
          <p>No provider keys set yet.</p>
          <p className="mt-1">
            Set <code className="rounded bg-slate-200 px-1 py-0.5 font-mono text-[11px] dark:bg-slate-800">OPENCODE_GO_API_KEY</code>,{' '}
            <code className="rounded bg-slate-200 px-1 py-0.5 font-mono text-[11px] dark:bg-slate-800">ZAI_API_KEY</code> or{' '}
            <code className="rounded bg-slate-200 px-1 py-0.5 font-mono text-[11px] dark:bg-slate-800">ZAI_CN_API_KEY</code> to add one.
          </p>
        </div>
      ) : (
        <div className="flex flex-1 flex-col gap-2 overflow-y-auto px-3 pb-3">
          {usage.map((u) => (
            <ProviderCard key={u.provider} usage={u} now={now} />
          ))}
        </div>
      )}
    </main>
  )
}
