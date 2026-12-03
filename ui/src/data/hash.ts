// The URL hash as a set of flags (`#settings,env` → settings, env): the
// `settings` flag deep-links to the settings view (source.ts); demo.ts reads
// the rest (`empty`, `env`, `update`).

export function hashFlags(): Set<string> {
  return new Set(
    location.hash
      .slice(1)
      .split(',')
      .map((f) => f.trim())
      .filter(Boolean),
  )
}
