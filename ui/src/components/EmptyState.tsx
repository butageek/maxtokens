import { KeyIcon, PlusIcon } from './icons'

/** No provider has a key yet: say what to do, and do it in one click. */
export function EmptyState({ store, onAdd }: { store: string | null; onAdd: () => void }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-4 px-8 text-center">
      <div className="flex h-16 w-16 items-center justify-center rounded-full bg-slate-200 text-slate-500 dark:bg-slate-800 dark:text-slate-400">
        <KeyIcon className="h-8 w-8" />
      </div>
      <div className="space-y-1">
        <h2 className="text-base font-semibold">No providers configured yet</h2>
        <p className="text-sm text-slate-600 dark:text-slate-400">
          Add an API key for OpenCode Go or z.ai GLM Coding Plan to see what is left of each quota window, and when it resets.
        </p>
      </div>
      <button type="button" className="btn-primary" onClick={onAdd} autoFocus>
        <PlusIcon className="h-4 w-4" />
        Add API key
      </button>
      <p className="text-xs text-slate-500 dark:text-slate-400">
        {store ? `Keys are saved in the ${store}. ` : ''}Environment variables (OPENCODE_GO_API_KEY, ZAI_API_KEY) work too.
      </p>
    </div>
  )
}
