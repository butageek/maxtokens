// Plain `vite dev` without MAXTOKENS_DEMO=1: no shell, no data — say so.

export function NotInApp() {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-6 text-center">
      <p className="text-sm font-semibold">This panel runs inside the MaxTokens app.</p>
      <p className="text-xs leading-4 text-text-secondary">
        Start it from the repo root with <code className="font-mono">npm run app:dev</code>, or preview it alone with demo data:{' '}
        <code className="font-mono">MAXTOKENS_DEMO=1 npm run dev</code> in <code className="font-mono">ui/</code>.
      </p>
    </div>
  )
}
