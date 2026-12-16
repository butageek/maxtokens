# Fixtures

Hand-written, synthetic JSON shaped like each provider's documented response.
No captured traffic, no account ids, no real numbers — if a provider changes
its shape, write the new shape here first and make the parser test fail.

| File | Provider | Case |
|---|---|---|
| `opencode_go_usage.json` | OpenCode Go | the documented example (weekly meter rate-limited) |
| `opencode_go_usage_rolling_only.json` | OpenCode Go | only the 5-hour meter present |
| `opencode_go_usage_empty.json` | OpenCode Go | `{"usage": {}}` → protocol error |
| `opencode_go_error_403.json` | OpenCode Go | body of a 403 (not parsed, kept for reference) |
| `zai_quota_intl.json` | z.ai | `TOKENS_LIMIT` pools + monthly `TIME_LIMIT` tool allowance; pools arrive out of order |
| `zai_quota_credits.json` | z.ai | credit-based plan: `CREDIT_LIMIT` pools with counters, minute units, a string `nextResetTime`, percent above 100 |
| `zai_no_plan.json` | z.ai | key without a coding plan (`success: false`) |
| `codex_usage.json` | OpenAI Codex | 5-hour + weekly windows, `credits` present |
| `codex_usage_full.json` | OpenAI Codex | `additional_rate_limits` (incl. a secondary-only weekly) + `code_review_rate_limit` |
| `codex_usage_weekly_only.json` | OpenAI Codex | only a weekly `primary_window` (must stay `weekly`, not `five-hour`) |
| `codex_usage_empty.json` | OpenAI Codex | no usable windows → protocol error |
| `antigravity_quota.json` | Google Antigravity | Gemini + Claude/GPT groups, each with weekly + 5-hour remaining fractions |
