// No provider has a key yet: calm Notion empty state directly on the flyout
// paper surface with a one-click jump to Settings.

import { BrandMark } from '@/components/fluent/brand-mark'
import { Add16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'

export function EmptyState({ store, onAdd }: { store: string | null; onAdd: () => void }) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 py-7 text-center">
      <BrandMark variant="tile" className="size-10" />
      <h2 className="mt-1 text-sm font-semibold text-text-primary">No providers connected</h2>
      <p className="text-xs leading-4.5 text-text-secondary">
        Add an API key for OpenCode Go or z.ai GLM Coding Plan to track quota and reset times from your tray.
      </p>
      <Button variant="primary" className="mt-2" onClick={onAdd} autoFocus>
        <Add16Regular />
        Add API key
      </Button>
      <p className="mt-1.5 text-[11px] leading-4 text-text-tertiary">
        {store ? `Saved in ${store}. ` : ''}OPENCODE_GO_API_KEY and ZAI_API_KEY work too.
      </p>
    </div>
  )
}
