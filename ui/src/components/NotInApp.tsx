/** Plain `vite dev` without MAXTOKENS_DEMO=1: no shell, no data — say so. */
export function NotInApp() {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-2 px-8 text-center">
      <p className="text-sm font-medium">This panel runs inside the MaxTokens app.</p>
      <p className="text-sm text-slate-600 dark:text-slate-400">
        Start it from the repo root with <code className="font-mono text-xs">npm run app:dev</code>, or preview it alone with demo data:{' '}
        <code className="font-mono text-xs">MAXTOKENS_DEMO=1 npm run dev</code> in <code className="font-mono text-xs">ui/</code>.
      </p>
    </div>
  )
}
