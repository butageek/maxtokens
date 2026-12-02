// Mirrors `usage-core`'s serde JSON (snake_case, RFC 3339 timestamps). The Rust
// side is the source of truth; keep the field names in sync with
// crates/usage-core/src/model.rs.

export type ProviderId = 'opencode-go' | 'zai' | 'zai-cn' | (string & {})

/** What a window's allowance is shared across. */
export type Scope = 'shared' | 'tools'

export type WindowStatus = 'ok' | 'rate_limited' | 'unknown'

/** Absolute counters when the provider reports them (not just a percent). */
export interface Amount {
  used: number
  total: number
  /** "tokens", "credits", "calls"… */
  unit: string
}

export interface QuotaWindow {
  id: string
  label: string
  /** Percent of the allowance consumed, 0–100. */
  used_percent: number
  /** Percent of the allowance left, 0–100. */
  remaining_percent: number
  /** RFC 3339, or null when the provider does not say. */
  resets_at: string | null
  scope: Scope
  status: WindowStatus
  amount?: Amount
}

export interface Usage {
  provider: ProviderId
  name: string
  plan?: string | null
  /** Seconds between two fetches; the reading is stale past 2× this. */
  interval_secs: number
  /** RFC 3339; null until the first successful fetch. */
  fetched_at?: string | null
  windows: QuotaWindow[]
  /** Error of the most recent fetch attempt, if it failed. */
  error?: string
}
