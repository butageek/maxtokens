// No provider has a key yet: say what to do, and do it in one click — the
// settings window opens on its API keys.

import { Add16Regular, Key20Regular } from '@/components/fluent/icons'

import { Button } from '@/components/ui/button'

export function EmptyState({ store, onAdd }: { store: string | null; onAdd: () => void }) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 pt-4 pb-5 text-center">
      <div className="flex size-10 items-center justify-center rounded-full bg-surface-muted text-text-secondary">
        <Key20Regular className="size-5" />
      </div>
      <h2 className="text-lg font-semibold">No providers yet</h2>
      <p className="text-xs leading-4 text-text-secondary">
        Add an API key for OpenCode Go or the z.ai GLM Coding Plan to see what is left of each quota window, and when it resets.
      </p>
      <Button variant="primary" className="mt-1" onClick={onAdd} autoFocus>
        <Add16Regular />
        Add API key
      </Button>
      <p className="text-xs leading-4 text-text-tertiary">
        {store ? `Keys are saved in the ${store}. ` : ''}OPENCODE_GO_API_KEY and ZAI_API_KEY work too.
      </p>
    </div>
  )
}
