# ADR-010 — Telegram Capture Bridge and the Capture Inbox protocol

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-07, §4.1, §6, §10.2 gate 7, §2.2 zone 6

## Decision

### Client
A **thin in-house Bot API client** in `hm-capture` (`reqwest` + `serde`, only the methods we use: `getMe`,
`deleteWebhook`, `getUpdates`, `getFile`, file download, `sendMessage`). Behind a `TelegramApi` trait so gate 7 can feed
recorded `getUpdates` JSON without network.
Rejected: `teloxide` (dispatcher framework, much larger dependency tree, last release 2025-07) and `frankenstein`
(fine, but we need ~6 methods and want full control over offset/transaction semantics).

### Polling loop (runs only while the desktop app is open)
- `getUpdates?timeout=50&allowed_updates=["message"]&offset=<last_update_id+1>`.
- **Exactly-once ingestion:** for each batch, inbox rows are inserted and `settings.telegram.last_update_id` is updated
  **in the same SQLite transaction**; `inbox_jobs.idempotency_key = telegram:<chat_id>:<message_id>` is `UNIQUE` as a second
  guard. A crash between download and commit re-fetches the update (Telegram keeps unconfirmed updates ~24 h) without duplicates.
- **Backoff:** network errors, sleep/resume timeouts and 5xx → exponential 1 s → 60 s with jitter; 429 honours
  `retry_after`; 409 Conflict (second consumer/webhook) → `deleteWebhook` once, then a Hungarian status in Settings.
- **Whitelist:** after pairing, any update whose `from.id` ≠ bound `telegram_user_id` (or not a private chat) is dropped
  silently, *before* any download; its offset is still advanced.

### Pairing (improves on SPEC's typed code, keeps it as fallback)
1. Teacher pastes the BotFather token → `getMe` validates it (shows bot name).
2. `[ Csatlakozás tesztelése ]` creates a one-time 6-digit code (valid 10 min) and shows **both**:
   - a QR code for the deep link `https://t.me/<bot>?start=482917` — scanning it with the phone opens Telegram and
     pressing START sends `/start 482917` automatically (no typing on the phone);
   - the typed fallback `/parositas 482917`.
3. On a matching code the desktop stores `telegram_user_id` + `chat_id`, replies
   *"Sikeresen összekapcsolva a Hahn-Matek asztali programmal!"*, and shows the bound ID.

### Inputs → jobs
- Photo: largest `PhotoSize`; image sent as *file/document* (uncompressed) is accepted for `image/*` MIME types.
  Bot download limit (20 MB) is far above phone photos.
- Album: each photo is its own job (one problem per photo is the common case) sharing `batch_id = media_group_id`;
  the batch is considered complete after 3 s without a new member, then one confirmation is sent
  (*"3 fotó megérkezett a sorozatból. Megtalálod a Beérkezett fotók között!"*).
- Caption → `teacher_hint` (album captions sit on the first message and are applied to the whole batch).
- Non-image messages get a short Hungarian help reply.

### Pipeline (shared with desktop photo drop)
`received → preprocessed (ADR-011) → ocr_running → awaiting_review → committed | discarded`, `failed` with
`error_message_hu`. Desktop drops use `idempotency_key = sha256:<bytes>`. Offline → jobs stay `preprocessed` with
`[ Feldolgozás AI-val, ha lesz internet ]`; the worker retries automatically when connectivity returns.
OCR completion of a Telegram job fires a native toast (*"Új feladat érkezett Telegramról — megtekintés a Beérkezett fotók között."*).

### Security
Bot token in the OS keyring (ADR-009). File URLs containing the token are never logged.

## Consequences
The JSON contract from SPEC §4.1 maps 1:1 onto `inbox_jobs` columns (`ocr_result` as JSON).

## Phase 3 implementation notes (2026-11-30)
- Crates: `reqwest` 0.13 (rustls) behind `TelegramApi`; `qrcode` 0.15 (`std`, `svg`, no `image` feature) for the pairing QR;
  `image` 0.25.10. Bot token: own keyring entry `HahnMatek / telegram-bot-token` (`hm_capture::token`), `ProviderKind` untouched.
- Exactly-once: `Store::ingest_inbox_batch` writes jobs and `telegram.last_update_id` (monotonic MAX) in one transaction;
  the idempotency key is checked before a redelivered photo is downloaded again. A transient download failure stops the batch
  and leaves that update unacknowledged. Cleared bindings are stored as empty settings values.
- Albums: the poll is shortened to 1 s while a batch is open; it closes after 3 s without a new member. Single photos
  are confirmed at once after processing. Pairing codes lock after 5 wrong attempts.
- Offline/missing key: job stays `preprocessed` with a Hungarian note; automatic retry every 60 s (not for a rejected key).
- OCR: `hm_ai::ocr::run_ocr` (Task::Ocr); result stored as the same JSON shape as the IPC `InboxOcr`.
  Sub-topics are accepted only when they match the seeded NAT vocabulary (unique containment allowed).
- Deviation: the native notification text is „Új feladat feldolgozva a telefonról!” (per the Phase 3 brief) instead of the
  wording above. `tauri-plugin-notification` 2.8.1 in the shell; main window has `dragDropEnabled: false`.
