//! In-memory ring buffer of AI calls for the Settings „Hibakeresés” view (ADR-017 §6).
//!
//! One [`AiCallRecord`] per HTTP round trip the router makes (plain answers, repair retries, tool rounds, connection
//! tests): when, which task/provider/model/thinking level, how long, the outcome code, the vendor's token counts, the
//! prompt id plus a truncated copy of the user text, the (truncated) answer text and the parsed JSON. **Never** stored:
//! API keys, request headers, image bytes. The buffer lives only in memory and holds the last [`CAPACITY`] calls.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::{ProviderKind, Thinking, Usage};

/// Records kept (oldest dropped first).
pub const CAPACITY: usize = 200;
/// Max characters of the user text kept per record.
pub const USER_TEXT_CHARS: usize = 4_000;
/// Max bytes of the answer text kept per record (≈ 20 kB).
pub const RESPONSE_BYTES: usize = 20_000;

/// What kind of round trip a record describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CallKind {
    /// First structured/plain request of a `complete` call.
    Complete,
    /// The single repair retry after an unparsable / schema-invalid answer.
    Repair,
    /// One native function-calling round (composer).
    Tools,
    /// Settings „Kapcsolat tesztelése”.
    ConnectionTest,
}

/// One AI call (developer-facing; the UI shows it only in the debug tab, never to the teacher in normal flows).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiCallRecord {
    /// Monotonic per app run.
    pub id: u64,
    /// Unix epoch milliseconds when the request was sent.
    #[ts(type = "number")]
    pub started_at_ms: u64,
    #[ts(type = "number")]
    pub duration_ms: u64,
    /// `Task` code (`group_b_mutation`, `model_solution`, `ocr`, `compose`, `connection_test`).
    pub task: String,
    pub kind: CallKind,
    pub provider: ProviderKind,
    pub model: String,
    pub thinking: Thinking,
    /// Answered by the tier's second-vendor model.
    pub fallback: bool,
    /// Stable id of the system prompt (prompt family + version), e.g. `variant.numbers_only.v2`.
    pub prompt_id: String,
    /// Pipeline-level attempt number (variant retries), when the caller sets it.
    pub attempt: Option<u8>,
    /// `None` on success, else a stable code: an `AiError` code (`bad_response`, `quota`, …) or a parse/validation
    /// code (`invalid_json`, `no_json`, `schema_invalid`).
    pub error: Option<String>,
    /// HTTP status of a successful round trip (200); errors carry their code in `error`.
    pub http_status: Option<u16>,
    pub finish_reason: Option<String>,
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
    #[ts(type = "number")]
    pub thinking_tokens: u64,
    #[ts(type = "number")]
    pub cached_input_tokens: u64,
    /// Request text parts, joined and truncated to [`USER_TEXT_CHARS`] (images are listed as `[kép]`).
    pub user_text: String,
    /// Answer text, truncated to [`RESPONSE_BYTES`].
    pub response_text: String,
    /// The parsed (repaired) JSON when parsing succeeded.
    #[ts(type = "unknown")]
    pub parsed_json: Option<Value>,
    /// Local schema-validation errors (English, developer-facing).
    pub validation_errors: Vec<String>,
}

impl AiCallRecord {
    pub fn set_usage(&mut self, u: &Usage) {
        self.input_tokens = u.input_tokens;
        self.output_tokens = u.output_tokens;
        self.thinking_tokens = u.thinking_tokens;
        self.cached_input_tokens = u.cached_input_tokens;
    }
}

/// Truncates on a char boundary at or below `max_bytes`, marking the cut.
pub fn truncate_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… [+{} bájt]", &s[..end], s.len() - end)
}

/// Truncates to `max` characters, marking the cut.
pub fn truncate_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{head}… [+{} karakter]", count - max)
}

/// Thread-safe ring buffer shared by every clone of a router (and by routers rebuilt after a settings change).
#[derive(Debug, Default)]
pub struct DebugLog {
    records: Mutex<VecDeque<AiCallRecord>>,
    next_id: AtomicU64,
}

impl DebugLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Next record id (call before sending; ids are unique even when pushes interleave).
    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn push(&self, record: AiCallRecord) {
        if let Ok(mut r) = self.records.lock() {
            if r.len() >= CAPACITY {
                r.pop_front();
            }
            r.push_back(record);
        }
    }

    /// Oldest first.
    pub fn snapshot(&self) -> Vec<AiCallRecord> {
        self.records
            .lock()
            .map(|r| r.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut r) = self.records.lock() {
            r.clear();
        }
    }
}

/// Wall-clock now in Unix milliseconds (0 if the clock is before 1970).
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: u64) -> AiCallRecord {
        AiCallRecord {
            id,
            started_at_ms: 0,
            duration_ms: 0,
            task: "ocr".into(),
            kind: CallKind::Complete,
            provider: ProviderKind::Gemini,
            model: "m".into(),
            thinking: Thinking::Low,
            fallback: false,
            prompt_id: "p".into(),
            attempt: None,
            error: None,
            http_status: Some(200),
            finish_reason: None,
            input_tokens: 0,
            output_tokens: 0,
            thinking_tokens: 0,
            cached_input_tokens: 0,
            user_text: String::new(),
            response_text: String::new(),
            parsed_json: None,
            validation_errors: Vec::new(),
        }
    }

    #[test]
    fn ring_buffer_keeps_the_last_records() {
        let log = DebugLog::new();
        for _ in 0..(CAPACITY + 5) {
            let id = log.next_id();
            log.push(rec(id));
        }
        let snap = log.snapshot();
        assert_eq!(snap.len(), CAPACITY);
        assert_eq!(snap[0].id, 6);
        assert_eq!(snap.last().unwrap().id, (CAPACITY + 5) as u64);
        log.clear();
        assert!(log.snapshot().is_empty());
    }

    #[test]
    fn truncation_is_char_safe() {
        let s = "árvíztűrő".repeat(10);
        let t = truncate_bytes(&s, 7);
        assert!(t.starts_with("árví") || t.starts_with("árv"));
        assert!(t.contains("bájt"));
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert!(truncate_chars("abcdef", 3).starts_with("abc…"));
    }
}
