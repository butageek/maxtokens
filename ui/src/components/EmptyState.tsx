import { KeyIcon, PlusIcon } from './icons'

/** No provider has a key yet: say what to do, and do it in one click. */
export function EmptyState({ store, onAdd }: { store: string | null; onAdd: () => void }) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 py-6 text-center">
      <div className="flex h-10 w-10 items-center justify-center rounded-full bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400">
        <KeyIcon className="h-5 w-5" />
      </div>
      <h2 className="text-[13px] font-semibold">No providers yet</h2>
      <p className="text-xs text-slate-500 dark:text-slate-400">
        Add an API key for OpenCode Go or the z.ai GLM Coding Plan to see what is left of each quota window, and when it resets.
      </p>
      <button type="button" className="btn-primary mt-1" onClick={onAdd} autoFocus>
        <PlusIcon className="h-3.5 w-3.5" />
        Add API key
      </button>
      <p className="text-[11px] text-slate-400 dark:text-slate-500">
        {store ? `Keys are saved in the ${store}. ` : ''}OPENCODE_GO_API_KEY and ZAI_API_KEY work too.
      </p>
    </div>
  )
}
