# ADR-009 — Provider-agnostic dual-tier AI router and default models

- Status: Accepted (revision 4, 2026-11-28: official API specs re-verified by the product owner; forward notes for Phases 3–4)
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
   - `gemini` — native `generateContent` with `responseSchema` and inline image data. **Gemini 4 constraints (verified):**
     - `thinkingConfig.thinkingLevel` is **always sent explicitly** (`LOW` / `MEDIUM` / `HIGH`) — the server default is `HIGH`,
       which would silently make cheap OCR calls slow and expensive;
     - `temperature`, `topP`, `topK` are **never sent** (fixed on Gemini 4; the adapter's request type has no such fields);
     - `maxOutputTokens` is left at the model default **65 536** (the adapter sends `65536` explicitly so a future server
       default change cannot shrink it; the hard floor is **≥ 32 768**), because thinking tokens count toward the output
       cap (a lower cap truncates the answer after the model has "thought");
     - **implicit caching only**: the adapter makes no explicit cache API calls; prompts are ordered stable-first
       (system prompt → schema/instructions → per-request content) so implicit prefix caching can hit.
4. **Capability-aware routing:** each model entry declares `vision: bool`. Requests containing images are routed only to
   vision-capable models; a text-only model (e.g. `deepseek-v4-pro`) is never offered for Tier 1 and a request with image
   parts to it is rejected before any network call (`AiError::ModelLacksVision`), with failover to the next vision model.
3. **Every response is validated locally** against the requested schema (`jsonschema` crate) before use; invalid →
   one automatic repair retry → Hungarian error state. Prompts and responses are never shown raw to the teacher.
5. **Settings (per tier):** provider, base URL, model ID, API key, timeout. Keys are stored in the **Windows Credential
   Manager** via `keyring` 4 (never in SQLite, never in backups, never in logs). A `[ Kapcsolat tesztelése ]` button sends
   a tiny request and reports in Hungarian (*"Sikeres kapcsolat."* / *"A kulcs nem érvényes."* / *"Nincs internetkapcsolat."*).
6. **Offline / failure degradation:** AI actions are disabled with a calm hint (*"Ehhez internetkapcsolat szükséges."*);
   inbox jobs wait in `preprocessed` with the retry button; nothing else in the app depends on AI.

## Revision 4 — verified official API specs (2026-11-28)

| Model ID | In / out per MTok | Access | Vision | Notes |
| --- | --- | --- | --- | --- |
| `gemini-4-hydrogen` | $1.50 / $7.50 | free + paid | yes | Default Tier 1 (`thinking_level: "low"`, sent explicitly — server default is `"high"`) and Tier 2 (`"medium"` for B Csoport, `"high"` for Modellmegoldás) |
| `gemini-4-carbon` | $4 / $20 (pricing starts 2026-12-01) | **paid only** | yes | Optional *high-precision* Tier 2 tier, selectable in Settings |
| `gemini-3.5-flash-lite` | $0.30 / $2.50 | — | yes | Budget Tier 1 |
| `deepseek-flash` | $0.30 / $1.20 (peak) | — | **yes** | Tier 1 fallback (vision supported) |
| `deepseek-v4-pro` | $1.32 / $3.96 (peak) | — | **no (text-only)** | Tier 2 fallback; **routing enforces text-only**: image-bearing requests never reach it (`AiError::ModelLacksVision` before any network call) |

Gemini 4 request rules (enforced by the adapter's request type, unit-tested):
1. **Implicit caching only** — no explicit `cachedContents` calls; prompts are ordered stable-first.
2. **Never send `temperature`, `topP`, `topK`** — the request struct has no such fields.
3. **`max_output_tokens`** left at the default `65536` (sent explicitly), never below `32768`.
4. **`thinking_level` always explicit** (`low` / `medium` / `high`).

Implementation notes (Phase 2): `AiSettings` carries optional `fast_fallback` / `reasoning_fallback` tier configs
(defaulting to the second-vendor rows of the table). Schemas that Gemini's `responseSchema` subset cannot express (e.g.
free-form diagram specs) are sent as `responseJsonSchema`; every answer is still validated locally with `jsonschema`.

### Forward notes (not implemented in Phases 1–2)
- **Phase 3 (Addendum B):** the mutation pipeline centers on
  `hm_ai::mutate_single_problem(problem, MutationMode::{NumbersOnly, StoryAndNumbers})`. Phase 2's whole-sheet
  B Csoport generator already calls this function per problem with `NumbersOnly`; `StoryAndNumbers` and the per-card
  *„Másik változat”* UI arrive in Phase 3. See ADR-007.
- **Phase 4 (Addendum C):** a native tool-calling worksheet composer in `crates/ai/src/composer.rs` (one read-only
  `search_bank` tool, max 3 tool rounds, Tier 1 `gemini-4-hydrogen` with `thinking_level` `medium`/`low`, fallback
  `deepseek-flash`). Its output may only reference problem IDs returned by `search_bank` in the same session; Rust rejects
  unknown IDs (`INV-AI-NO-FABRICATION`). No MCP server, no new crates, no new tables.

## Phase 3–4 implementation notes (2026-11-29)

**Router audit (rev. 4 constraints re-tested).** Gemini requests (plain and tool-calling) share one
`GenerationConfig` type without sampling fields: `thinkingConfig.thinkingLevel` is always explicit, `maxOutputTokens`
is always 65 536, nothing calls `cachedContents`. DeepSeek is only a candidate once its key is stored (also covered for
the outage path). Image-bearing requests — plain or tool-calling — never reach `deepseek-v4-pro` or a custom
OpenAI-compatible id (`ModelLacksVision` before any HTTP call, failover to the next vision model).

**Native function calling (`hm_ai::tools`, `Router::complete_tools`).** Provider-neutral `ToolDecl` / `ToolCall` /
`ToolResult` / `Message` types; one round per call, `ToolChoice::{Auto, None}`.
- Gemini: `tools[].functionDeclarations` (`parameters` in the OpenAPI subset, else `parametersJsonSchema`),
  `toolConfig.functionCallingConfig.mode` `AUTO`/`NONE`, results as `functionResponse` parts (non-object results wrapped
  as `{"result": …}`). The model's `content` is echoed back **verbatim**, so every `thoughtSignature` on
  `functionCall` (and text) parts returns exactly as received, as Gemini 3+/4 requires; a turn without a raw copy is
  rebuilt with `ToolCall::thought_signature` on its part. Consecutive user parts (tool results + a follow-up text) are
  merged into one user turn.
- OpenAI-compatible (deepseek-flash fallback): `tools[{type:"function"}]`, `tool_choice` `"auto"`/`"none"`, assistant
  message echoed verbatim (incl. `tool_calls` and any `reasoning_content`), results as `role:"tool"` messages.
- Anthropic: `tools[].input_schema`, `tool_choice {type}`, assistant blocks echoed verbatim (thinking signatures),
  results as `tool_result` blocks.
- Because the echo is provider-native, a conversation is **pinned** (`tools::Route`) to the model that answered its
  first round; failover only happens on round 1.
- The final structured answer is not requested via `responseSchema` (combining it with function calling is not
  relied on): the schema goes into the system prompt and the answer is validated locally (one repair message).

**Composer (`hm_ai::composer`, Addendum C).** `Task::Compose` → Tier 1, thinking MEDIUM, text only. One tool,
`search_bank`, executed through the `BankSearch` trait (`hm-app` → `hm_store::compose::compose_candidates`, a new
read-only query; strict `source_kind` / `exam_year` range / `exam_part`; `own` also matches source-less problems; ≤ 35
summaries, statement preview ≤ 200 characters). Loop: ≤ 3 executed tool rounds; the 4th request is sent with
`ToolChoice::None` plus a "budget used up" note, and a model that still calls tools ends with `RoundLimit`
(`ai_bad_response`). Arguments are parsed leniently and invalid codes are returned to the model as tool errors.
`INV-AI-NO-FABRICATION`: ids not returned by this session's searches → one corrective message, then dropped; empty
selection → `ComposerNoMatch`. `selected_ids` are stable-sorted by `nehezseg` in Rust. The sheet items are built from
the bank records (`convert::item_from_problem`, same rules as the frontend copy), never from model text.
`composer_swap` has no router access at all.

## Default model IDs (revision 3 — official details verified by the product owner on 2026-11-28)

The sandbox open items of revision 2 (unverifiable IDs/prices) are **closed** by these confirmed values:

| Model ID | Price (in / out per MTok) | Access | Vision | Use |
| --- | --- | --- | --- | --- |
| `gemini-4-hydrogen` | $1.50 / $7.50 | free + paid tiers | yes | **Default for Tier 1 and Tier 2** |
| `gemini-4-carbon` | $4 / $20 from 2026-12-01 | paid only | yes | Optional *high-precision* Tier 2 choice in Settings |
| `gemini-3.5-flash-lite` | $0.30 / $2.50 | — | yes | Selectable budget Tier 1 |
| `deepseek-flash` | $0.30 / $1.20 (peak) | — | **yes** | Second-vendor fallback, Tier 1 |
| `deepseek-v4-pro` | $1.32 / $3.96 (peak) | — | **no** | Second-vendor fallback, Tier 2 — **text-only routing enforced** |
| `claude-sonnet-5-5`, `claude-haiku-5-5` | $2 / $10 · $0.10 / $0.50 | — | yes | Selectable |

### Defaults per task
| Task | Tier | Model | `thinkingLevel` |
| --- | --- | --- | --- |
| Vision OCR, metadata tagging, diagram bounding boxes | 1 | `gemini-4-hydrogen` | `LOW` (explicit) |
| B Csoport mutation (output is verifier-gated, ADR-007) | 2 | `gemini-4-hydrogen` | `MEDIUM` |
| Modellmegoldás, difficulty-parity audit | 2 | `gemini-4-hydrogen` | `HIGH` |
| Fallback when Google fails (5xx/timeout/quota) or "takarékos mód" | 1 / 2 | `deepseek-flash` / `deepseek-v4-pro` | provider equivalent |

Rationale:
- Math correctness is saturated for this level (public MathArena AIME 2026 snapshots: DeepSeek V4-Pro ≈ 96.7 %, V4-Flash ≈
  95.8 %; NAT 2020 problems are far easier) and every Tier 2 output is checked by the deterministic verifier. Hungarian
  pedagogical prose, structured-output reliability and handwriting OCR quality are the differentiators.
- **One model, one Google key** for both tiers keeps the setup wizard to a single key; the thinking level, not the model,
  separates cheap OCR from careful derivations. Hydrogen's free tier lets the teacher try everything before paying.
- **Carbon** stays one click away (*"Legpontosabb (drágább) modell"* in Settings) for teachers who want maximum precision;
  at $4/$20 it is ≈ 2.7× Hydrogen's price.
- DeepSeek (hosted in China) is off until a DeepSeek key is entered; photos go there only as a Tier 1 fallback.
- Rough heavy month (≈ 100 photos; ≈ 20 sheets × 8 problems with B Csoport + Modellmegoldás, ≈ 1–2 M output tokens incl.
  thinking): Hydrogen ≈ $1–2 (Tier 1) + ≈ $8–15 (Tier 2). Phase 2 replaces this with measured tokens per task.

### Remaining validation (not blocking)
- Phase 3 still runs a small local OCR eval (≈ 20 of the teacher's real handwritten photos) across `gemini-4-hydrogen`
  (`LOW`), `gemini-3.5-flash-lite` and `deepseek-flash` to confirm `LOW` is enough for handwriting.

Base URLs: `https://generativelanguage.googleapis.com`, `https://api.deepseek.com`, `https://api.anthropic.com`.

## Consequences
- Swapping provider/model is a Settings change, no rebuild. Default IDs live in one Rust constant table with a
  unit test so a future update is a one-line diff.
- Router tests use a mock HTTP server (`wiremock`) with recorded fixtures per adapter; no network in CI.

## Note 2026-11-30: owner-managed model registry and per-host keys
- The owner (developer), not the teacher, switches models. `AiSettings.custom_models: Vec<CustomModel>` (`#[serde(default)]`,
  old settings JSON still loads) adds any vendor's model by exact ID: `{ id (uuid), provider, base_url, model, vision, label? }`.
  The Settings picker lists the built-in `DEFAULT_MODELS` plus custom models, each usable for either tier or as fallback.
- Routing honours the custom entry's `vision` flag (`AiSettings::vision_for`): a text-only custom model yields
  `ModelLacksVision` before any network call and failover still reaches a vision model. Provider-specific request rules
  stay in the adapters, so a custom Gemini model gets explicit `thinkingLevel`, no sampling fields, 65536 output tokens
  and no cache calls (all Gemini 4 rules unchanged).
- Keys: still one slot per provider for Gemini, Anthropic and DeepSeek (`api.deepseek.com`). An OpenAI-compatible model
  on any other host uses its own slot, keyring entry `ai-host-<host>` (never SQLite). `SecretStore` gained slot-based
  methods (`get_slot/set_slot/delete_slot`, `get_for/has_key_for/set_for`); `KeyStatus.host` (optional) and
  `set_api_key { host? }` are additive. The router selects the key by (provider, host); DeepSeek stays inactive until
  its key exists. Known limit: an OpenAI-compatible key stored before this change belongs to DeepSeek only.

## Note 2026-11-30: parsing, DeepSeek effort, debug log (ADR-017)
- Every structured answer goes through `schema::parse_model_json` (fence/prose stripping, LaTeX-in-JSON escape repair
  before and after parsing) and `prune_undeclared` before local validation; one repair retry, then `bad_response`.
- DeepSeek (`/models` lists effort levels `low`/`high`/`max`): `reasoning_effort` is sent for every `deepseek-*` model,
  Low → `low`, Medium/High → `high`. `reasoning_content` is never parsed as the answer.
- `Usage` gained `thinking_tokens` and `cached_input_tokens`; every round trip is recorded in an in-memory ring buffer
  (`hm_ai::debug`, 200 records, no keys/headers/images) exposed as `ai_debug_log` / `ai_debug_clear`.
- Observed: Gemini implicit caching almost never hits on the variant prompt (2.4k of 404k input tokens in the live
  runs); DeepSeek prefix caching does (1.3k–6.9k tokens per call).
