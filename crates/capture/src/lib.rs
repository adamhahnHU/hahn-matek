//! `hm-capture` — Software Part 2 runtime inside the desktop process (Phase 3).
//!
//! * [`telegram`]: thin Bot API client behind the [`telegram::TelegramApi`] trait (ADR-010).
//! * [`worker`]: long-polling worker, exactly-once ingestion, strict allowlist, album batches, pairing.
//! * [`pairing`]: one-time code, deep link, QR code SVG.
//! * [`ingest`]: Capture Inbox ingestion shared by Telegram and the desktop photo drop (SPEC §4.1): preprocessing,
//!   Vision OCR through [`ingest::OcrEngine`], offline retry.
//! * [`enhance`]: deterministic handwriting image enhancement (ADR-011).
//! * [`figure_claim`]: an editor placeholder that takes the next Telegram photo as a figure.
//! * [`token`]: bot token in the OS keyring.
//!
//! This crate and `hm-ai` are the only places that touch the network.

pub mod enhance;
pub mod figure_claim;
pub mod ingest;
pub mod pairing;
pub mod telegram;
pub mod token;
pub mod util;
pub mod worker;

use std::sync::Arc;

pub use hm_store::inbox::{JobSource, JobStatus};

/// State of the background long-polling worker (mirrors the IPC `PollingState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollingState {
    Stopped,
    Running,
    Offline,
    Conflict,
    InvalidToken,
}

/// Something the UI should learn about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureEvent {
    /// Any `inbox_jobs` change.
    InboxChanged,
    /// Telegram work finished and awaits review (`count` jobs / one album).
    Ready { count: u32, source: JobSource },
    /// Polling state or pairing changed.
    Status(PollingState),
}

/// Event callback shared by the worker and the ingestion service.
pub type EventFn = Arc<dyn Fn(CaptureEvent) + Send + Sync>;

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
