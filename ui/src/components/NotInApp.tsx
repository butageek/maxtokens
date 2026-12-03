/** Plain `vite dev` without MAXTOKENS_DEMO=1: no shell, no data — say so. */
export function NotInApp() {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-6 text-center">
      <p className="text-[13px] font-medium">This panel runs inside the MaxTokens app.</p>
      <p className="text-xs text-slate-500 dark:text-slate-400">
        Start it from the repo root with <code className="font-mono text-[11px]">npm run app:dev</code>, or preview it alone with demo data:{' '}
        <code className="font-mono text-[11px]">MAXTOKENS_DEMO=1 npm run dev</code> in <code className="font-mono text-[11px]">ui/</code>.
      </p>
    </div>
  )
}
