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

## Default model IDs (editable; verified via search on 2026-11-28, official docs hosts unreachable from the build sandbox)
| Tier | Role | Provider / model ID | Notes |
| --- | --- | --- | --- |
| 1 | Primary (Vision OCR, tagging, bbox) | DeepSeek `deepseek-flash` | V4.1 Flash, native image input; `deepseek-v4-flash` retired and routed to it. |
| 1 | Backup | Google `gemini-3.5-flash-lite` | Strong handwriting OCR, structured output, very low cost. |
| 1 | Option | Anthropic `claude-haiku-5-5` | Vision + structured outputs, $0.10 / $0.50 per MTok list price. |
| 2 | Primary (B Csoport, Modellmegoldás) | DeepSeek `deepseek-v4-pro` | Reasoning model; peak/off-peak pricing. |
| 2 | Alternatives | Anthropic `claude-sonnet-5-5`, Google `gemini-3.8-flash` | Selectable in Settings. |

Base URLs: `https://api.deepseek.com`, `https://api.anthropic.com`, `https://generativelanguage.googleapis.com`.

## Consequences
- Swapping provider/model is a Settings change, no rebuild. Default IDs live in one Rust constant table with a
  unit test so a future update is a one-line diff.
- Router tests use a mock HTTP server (`wiremock`) with recorded fixtures per adapter; no network in CI.
