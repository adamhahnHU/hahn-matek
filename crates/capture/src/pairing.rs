//! One-time pairing (ADR-010): a 6-digit code valid 10 minutes, accepted as the `/start <code>` deep link (QR) or the
//! typed `/parositas <code>` fallback. After five wrong attempts the code is void.

use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use crate::util::random_u48;

pub const PAIRING_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_ATTEMPTS: u8 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    code: String,
    expires: SystemTime,
    attempts: u8,
}

/// Shared between the desktop commands and the polling worker.
#[derive(Debug, Default)]
pub struct Pairing {
    pending: Mutex<Option<Pending>>,
}

/// A freshly generated code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCode {
    pub code: String,
    pub expires: SystemTime,
}

impl Pairing {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces any previous code.
    pub fn start(&self, now: SystemTime) -> NewCode {
        let code = format!("{:06}", random_u48() % 1_000_000);
        let expires = now + PAIRING_TTL;
        if let Ok(mut p) = self.pending.lock() {
            *p = Some(Pending {
                code: code.clone(),
                expires,
                attempts: 0,
            });
        }
        NewCode { code, expires }
    }

    pub fn is_pending(&self, now: SystemTime) -> bool {
        self.pending
            .lock()
            .map(|p| p.as_ref().is_some_and(|p| p.expires > now))
            .unwrap_or(false)
    }

    pub fn cancel(&self) {
        if let Ok(mut p) = self.pending.lock() {
            *p = None;
        }
    }

    /// Checks a code sent from the phone; a match consumes it. Wrong codes count towards the attempt limit.
    pub fn try_consume(&self, code: &str, now: SystemTime) -> bool {
        let Ok(mut guard) = self.pending.lock() else {
            return false;
        };
        let Some(p) = guard.as_mut() else {
            return false;
        };
        if p.expires <= now {
            *guard = None;
            return false;
        }
        if p.code == code.trim() {
            *guard = None;
            return true;
        }
        p.attempts += 1;
        if p.attempts >= MAX_ATTEMPTS {
            *guard = None;
        }
        false
    }
}

/// Extracts the code of `/start <code>`, `/start@MyBot <code>` or `/parositas <code>`; `None` for anything else
/// (including a bare `/start`).
pub fn parse_pairing_command(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let cmd = parts.next()?;
    let name = cmd.strip_prefix('/')?;
    let name = name.split('@').next()?.to_lowercase();
    if name != "start" && name != "parositas" {
        return None;
    }
    let code = parts.next()?;
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())).then(|| code.to_string())
}

pub fn deep_link(bot_username: &str, code: &str) -> String {
    format!("https://t.me/{bot_username}?start={code}")
}

pub fn fallback_command(code: &str) -> String {
    format!("/parositas {code}")
}

/// Self-contained black-on-white `<svg>` (no external references) of `data`.
pub fn qr_svg(data: &str) -> Option<String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    let xml = code
        .render::<svg::Color>()
        .min_dimensions(220, 220)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    // Drop the XML prolog so the string can be inlined into HTML.
    xml.find("<svg").map(|i| xml[i..].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn code_is_six_digits_and_valid_ten_minutes() {
        let p = Pairing::new();
        let c = p.start(t(1000));
        assert_eq!(c.code.len(), 6);
        assert!(c.code.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(c.expires, t(1600));
        assert!(p.is_pending(t(1599)));
        assert!(!p.is_pending(t(1600)));
        assert!(!p.try_consume(&c.code, t(1600)), "expired");
        assert!(!p.is_pending(t(1000)), "expired code is dropped");
    }

    #[test]
    fn match_consumes_and_wrong_codes_lock_out() {
        let p = Pairing::new();
        let c = p.start(t(0));
        assert!(!p.try_consume("000000x", t(1)));
        assert!(p.try_consume(&c.code, t(2)));
        assert!(!p.try_consume(&c.code, t(3)), "single use");
        let c = p.start(t(0));
        let wrong = if c.code == "111111" { "222222" } else { "111111" };
        for _ in 0..5 {
            assert!(!p.try_consume(wrong, t(1)));
        }
        assert!(!p.try_consume(&c.code, t(2)), "locked after five wrong attempts");
    }

    #[test]
    fn parses_deep_link_and_typed_fallback() {
        assert_eq!(parse_pairing_command("/start 482917").as_deref(), Some("482917"));
        assert_eq!(
            parse_pairing_command("/start@HahnMatekBot 482917").as_deref(),
            Some("482917")
        );
        assert_eq!(
            parse_pairing_command("/parositas 482917").as_deref(),
            Some("482917")
        );
        assert_eq!(
            parse_pairing_command("  /PAROSITAS   482917 ").as_deref(),
            Some("482917")
        );
        assert_eq!(parse_pairing_command("/start"), None);
        assert_eq!(parse_pairing_command("/start 12345"), None);
        assert_eq!(parse_pairing_command("/start abcdef"), None);
        assert_eq!(parse_pairing_command("hello 482917"), None);
        assert_eq!(deep_link("hm_bot", "482917"), "https://t.me/hm_bot?start=482917");
        assert_eq!(fallback_command("482917"), "/parositas 482917");
    }

    #[test]
    fn qr_is_inline_svg_without_external_references() {
        let svg = qr_svg("https://t.me/hm_bot?start=482917").unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(!svg.contains("<image") && !svg.contains("href"));
    }
}
