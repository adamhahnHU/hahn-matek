//! `hm-capture` — Software Part 2 runtime inside the desktop process (Phase 3).
//!
//! * Telegram Bot long-polling with durable offsets and strict user whitelist (ADR-010).
//! * Capture Inbox ingestion shared by Telegram and desktop photo drops (SPEC §4.1).
//! * Deterministic handwriting image enhancement (ADR-011).

use serde::{Deserialize, Serialize};

/// Lifecycle of a capture job (SPEC §4.1 `status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Received,
    Preprocessed,
    OcrRunning,
    AwaitingReview,
    Committed,
    Discarded,
    Failed,
}

/// Where a capture job came from (SPEC §4.1 `source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobSource {
    TelegramBot,
    DesktopFileDrop,
}

/// Idempotency key for a Telegram message (`telegram:<chat_id>:<message_id>`).
pub fn telegram_idempotency_key(chat_id: i64, message_id: i64) -> String {
    format!("telegram:{chat_id}:{message_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_values_match_spec() {
        assert_eq!(telegram_idempotency_key(42, 7), "telegram:42:7");
        assert_eq!(
            serde_json::to_string(&JobStatus::OcrRunning).unwrap(),
            "\"ocr_running\""
        );
        assert_eq!(
            serde_json::to_string(&JobSource::DesktopFileDrop).unwrap(),
            "\"desktop_file_drop\""
        );
    }
}
