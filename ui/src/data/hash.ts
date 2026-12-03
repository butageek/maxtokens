// The URL hash as a set of flags for the demo backend (demo.ts): `#empty`,
// `#env`, `#update`, comma-separated — e.g. `?view=settings#update,env`.

export function hashFlags(): Set<string> {
  return new Set(
    location.hash
      .slice(1)
      .split(',')
      .map((f) => f.trim())
      .filter(Boolean),
  )
}
