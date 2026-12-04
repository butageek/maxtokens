// No provider has a key yet: elevated onboarding card inside the Mica shell
// with our Concept 1 brand tile and a one-click jump to Settings.

import { BrandMark } from '@/components/fluent/brand-mark'
import { Add16Regular } from '@/components/fluent/icons'
import { Button } from '@/components/ui/button'

export function EmptyState({ store, onAdd }: { store: string | null; onAdd: () => void }) {
  return (
    <div className="px-3 pt-1 pb-3">
      <div className="flex flex-col items-center gap-2 rounded-lg border border-stroke bg-surface-card px-5 py-5 text-center shadow-card">
        <BrandMark variant="tile" className="size-11" />
        <h2 className="mt-1 text-base font-semibold text-text-primary">No providers yet</h2>
        <p className="text-xs leading-4 text-text-secondary">
          Add an API key for OpenCode Go or the z.ai GLM Coding Plan to see remaining quota and reset times at a glance.
        </p>
        <Button variant="primary" className="mt-1.5" onClick={onAdd} autoFocus>
          <Add16Regular />
          Add API key
        </Button>
        <p className="mt-1 text-xs leading-4 text-text-tertiary">
          {store ? `Saved in ${store}. ` : ''}OPENCODE_GO_API_KEY and ZAI_API_KEY work too.
        </p>
      </div>
    </div>
  )
}
