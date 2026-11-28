# ADR-009 — Provider-agnostic dual-tier AI router and default models

- Status: Accepted
- Date: 2026-11-28
- Spec: §5.6, §2.2 zone 5, INV-04 (offline degradation), INV-09

## Decision
1. `hm-ai` exposes one trait used by every pipeline:
   `async fn complete(&self, tier: Tier, req: AiRequest) -> Result<AiResponse, AiError>` where `AiRequest` carries a
   system prompt, user parts (text + images as bytes), and an optional **JSON Schema** for structured output.
2. Three wire adapters (raw HTTPS via `reqwest` + rustls; no vendor SDKs exist for Rust):
   - `openai_compatible` — Chat Completions shape, configurable base URL (DeepSeek, OpenRouter, any compatible host).
     Structured output via `response_format: json_schema` where supported, else JSON mode + local schema validation.
   - `anthropic` — Messages API (`POST /v1/messages`); structured output via `output_config.format` (JSON schema);
     images as base64 `image` blocks. Notes for current models: no assistant prefill; `thinking: {type:"disabled"}` is
     rejected on Sonnet 5.5 (leave adaptive thinking on and set `output_config.effort`); the server-side refusal
     `fallbacks` option is enabled by default for Sonnet 5.5 calls (beta `server-side-fallback-2026-07-01`,
     `fallbacks: "default"`); check `stop_reason` (incl. `refusal`) before reading content.
   - `gemini` — native `generateContent` with `responseSchema` and inline image data.
3. **Every response is validated locally** against the requested schema (`jsonschema` crate) before use; invalid →
   one automatic repair retry → Hungarian error state. Prompts and responses are never shown raw to the teacher.
4. **Settings (per tier):** provider, base URL, model ID, API key, timeout. Keys are stored in the **Windows Credential
   Manager** via `keyring` 4 (never in SQLite, never in backups, never in logs). A `[ Kapcsolat tesztelése ]` button sends
   a tiny request and reports in Hungarian (*"Sikeres kapcsolat."* / *"A kulcs nem érvényes."* / *"Nincs internetkapcsolat."*).
5. **Offline / failure degradation:** AI actions are disabled with a calm hint (*"Ehhez internetkapcsolat szükséges."*);
   inbox jobs wait in `preprocessed` with the retry button; nothing else in the app depends on AI.

## Default model IDs (revised 2026-11-28 after product-owner input: "best affordable math model + a cheap but solid one; two vendors are fine")

### What actually matters for this workload
- **Math correctness is saturated.** Public MathArena AIME 2026 snapshots (2026-11-13) put DeepSeek V4-Pro at ~96.7 % and
  V4-Flash at ~95.8 %; NAT 2020 high-school problems (even *emelt*) are far easier than AIME. And every Tier 2 answer goes
  through the deterministic verifier (ADR-007) anyway. So the differentiators are **natural Hungarian pedagogical prose**
  (Modellmegoldás is read by students), **reliable structured output**, and **handwriting OCR quality** — not raw math score.
- **Volume is tiny** (one teacher). Rough monthly estimate, heavy use: ~100 photos (≈ 0.2 M input / 0.15 M output tokens)
  and ~20 sheets × 8 problems of B Csoport + Modellmegoldás (≈ 1–2 M output tokens including thinking).
  OCR costs cents to ~1–2 USD/month on any candidate, so pick Tier 1 for quality. Tier 2 is where price is noticeable.

| Tier | Role | Provider / model ID | Thinking | List price (in / out per MTok) | Est. heavy month |
| --- | --- | --- | --- | --- | --- |
| 2 | **Primary** (B Csoport, Modellmegoldás, parity audit) | Google `gemini-4-carbon` | `high` for Modellmegoldás, `medium` for B Csoport mutation (verifier-gated) | $2 / $10, reportedly **$4 / $20 from 2026-12-01** | ≈ $10–40 |
| 2 | Fallback (second vendor / outage / budget mode) | DeepSeek `deepseek-v4-pro` | max | ≈ $0.66–1.32 / $1.98–3.96 (peak/off-peak) | ≈ $2–8 |
| 2 | Selectable | Google `gemini-4-hydrogen`, Anthropic `claude-sonnet-5-5`, Alibaba `qwen3.8-max` (OpenAI-compatible) | — | $1.50/$7.50 · $2/$10 · $2/$6 | — |
| 1 | **Primary** (Vision OCR, tagging, diagram bbox) | Google `gemini-4-hydrogen` | `low` | $1.50 / $7.50 | ≈ $1–2 |
| 1 | Fallback (second vendor) | DeepSeek `deepseek-flash` (V4.1 Flash, native vision) | — | ≈ $0.15–0.30 / $0.60–1.20 | < $0.20 |
| 1 | Selectable (cheapest) | Google `gemini-3.5-flash-lite`, Anthropic `claude-haiku-5-5` | — | very low · $0.10 / $0.50 | cents |

Why this shape:
- **One Google key covers both primaries** (simplest setup wizard); DeepSeek is the second vendor for automatic failover
  (5xx/timeouts/quota) and a "takarékos mód" budget switch. Qwen 3.8 Max is not a budget option ($2/$6 flagship pricing), so it
  is selectable but not a default.
- **Tier 1 = Hydrogen rather than Flash-Lite:** handwriting OCR mistakes cost the teacher review time, while the price
  difference at this volume is ~1 USD/month. Flash-Lite stays one click away.
- **Thinking level is a per-tier setting** (`low|medium|high`), shown in Hungarian as *Gyors / Közepes / Alapos*; the router
  maps it to each provider's parameter (Gemini thinking level, DeepSeek reasoning mode, Anthropic `output_config.effort`).
- **Privacy note:** DeepSeek is hosted in China. It is a fallback only, and photos are sent to it only if the teacher enables
  the second vendor in Settings (off until a DeepSeek key is entered).

### Verification debt (must close in Phase 2/3, not assumed)
- Model IDs and prices above come from search results and aggregators; the official Google/DeepSeek docs hosts were not
  reachable from the build sandbox. The Settings connection test validates the ID live.
- Phase 3 runs a **small local OCR eval** (≈ 20 real handwritten photos from the teacher, Hungarian text + formulas) across
  Hydrogen, Flash-Lite and `deepseek-flash` before the Tier 1 default is frozen.
- Phase 2 measures actual tokens per B Csoport sheet and per Modellmegoldás to replace the estimates above and to decide
  whether `medium` thinking suffices for Modellmegoldás.

Base URLs: `https://generativelanguage.googleapis.com`, `https://api.deepseek.com`, `https://api.anthropic.com`,
Alibaba Model Studio international OpenAI-compatible endpoint (configured when selected).

## Consequences
- Swapping provider/model is a Settings change, no rebuild. Default IDs live in one Rust constant table with a
  unit test so a future update is a one-line diff.
- Router tests use a mock HTTP server (`wiremock`) with recorded fixtures per adapter; no network in CI.
