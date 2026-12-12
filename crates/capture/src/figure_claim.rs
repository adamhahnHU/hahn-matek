//! „Ábra fotóról”: a placeholder in the editor waits for the next photo the paired phone sends to the bot.
//!
//! The editor opens a claim; while one is waiting, the Telegram worker turns the next photo of the bound account
//! into a figure ([`crate::enhance::photo_figure`]) instead of a Beérkezett fotók job, and the editor collects it by
//! polling the claim. Only one claim waits at a time: opening a new one closes the older one, so a photo can never
//! land in two places. Claims live in memory only (a restart forgets them, and the placeholder says so).

use std::collections::HashMap;
use std::sync::Mutex;

use hm_store::model::Figure;

/// Why the cleaned photo went in instead of an editable figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedrawFallback {
    /// The drawing is not a kind the program can draw.
    NotDrawable,
    /// No AI key (or the key / model is not usable).
    NoKey,
    /// No internet, quota or timeout.
    Offline,
    /// The AI answer did not give a figure that draws.
    Failed,
}

/// Where one claim stands.
#[derive(Debug, Clone, PartialEq)]
pub enum ClaimState {
    Waiting,
    /// The photo arrived and is being turned into a figure.
    Working,
    /// The figure, and why it is the cleaned photo when it is not an editable figure.
    Ready(Box<Figure>, Option<RedrawFallback>),
    /// The photo could not be read as an image.
    Failed,
}

#[derive(Debug, Default)]
struct Inner {
    /// The claim the next photo goes to.
    active: Option<String>,
    states: HashMap<String, ClaimState>,
}

#[derive(Debug, Default)]
pub struct FigureClaims {
    inner: Mutex<Inner>,
}

impl FigureClaims {
    /// Opens a new waiting claim and returns its id; an older waiting claim is closed.
    pub fn open(&self) -> String {
        let id = uuid::Uuid::now_v7().to_string();
        if let Ok(mut g) = self.inner.lock() {
            if let Some(old) = g.active.take() {
                g.states.remove(&old);
            }
            g.states.insert(id.clone(), ClaimState::Waiting);
            g.active = Some(id.clone());
        }
        id
    }

    /// The claim waiting for the next photo, if any.
    pub fn waiting(&self) -> Option<String> {
        self.inner.lock().ok().and_then(|g| g.active.clone())
    }

    /// Takes the waiting claim (the photo now belongs to it, state `Working`): later photos go to the inbox again.
    pub fn take_waiting(&self) -> Option<String> {
        let mut g = self.inner.lock().ok()?;
        let id = g.active.take()?;
        g.states.insert(id.clone(), ClaimState::Working);
        Some(id)
    }

    /// Takes this claim for a photo picked on the computer; `false` when it is not the waiting one.
    pub fn take(&self, id: &str) -> bool {
        let Ok(mut g) = self.inner.lock() else {
            return false;
        };
        if g.active.as_deref() != Some(id) {
            return false;
        }
        g.active = None;
        g.states.insert(id.to_string(), ClaimState::Working);
        true
    }

    /// `None` when the claim was closed (or never existed).
    pub fn status(&self, id: &str) -> Option<ClaimState> {
        self.inner.lock().ok().and_then(|g| g.states.get(id).cloned())
    }

    /// Records the outcome of a taken claim; `false` (nothing stored) when the editor closed it meanwhile.
    pub fn finish(&self, id: &str, state: ClaimState) -> bool {
        if let Ok(mut g) = self.inner.lock()
            && let Some(slot) = g.states.get_mut(id)
        {
            *slot = state;
            return true;
        }
        false
    }

    /// The editor is done with the claim (figure inserted, or the placeholder was removed).
    pub fn close(&self, id: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.states.remove(id);
            if g.active.as_deref() == Some(id) {
                g.active = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fig() -> Figure {
        Figure::Asset {
            id: "f".into(),
            path: "photos/f.png".into(),
            mime: "image/png".into(),
            alt_hu: None,
            width_mm: None,
        }
    }

    #[test]
    fn one_claim_waits_at_a_time() {
        let c = FigureClaims::default();
        let a = c.open();
        let b = c.open();
        assert_eq!(c.status(&a), None, "the older claim is closed");
        assert_eq!(c.waiting().as_deref(), Some(b.as_str()));
        assert_eq!(c.status(&b), Some(ClaimState::Waiting));
    }

    #[test]
    fn taken_claim_gets_its_figure_once() {
        let c = FigureClaims::default();
        let a = c.open();
        assert_eq!(c.take_waiting().as_deref(), Some(a.as_str()));
        assert_eq!(c.waiting(), None, "the next photo goes to the inbox");
        assert_eq!(c.status(&a), Some(ClaimState::Working));
        assert!(!c.take(&a), "a taken claim cannot be taken again");
        assert!(c.finish(&a, ClaimState::Ready(Box::new(fig()), None)));
        assert_eq!(c.status(&a), Some(ClaimState::Ready(Box::new(fig()), None)));
        c.close(&a);
        assert_eq!(c.status(&a), None);
    }

    #[test]
    fn finishing_a_closed_claim_is_ignored() {
        let c = FigureClaims::default();
        let a = c.open();
        let taken = c.take_waiting().unwrap();
        c.close(&a);
        assert!(!c.finish(&taken, ClaimState::Failed));
        assert_eq!(c.status(&a), None);
    }

    #[test]
    fn a_local_photo_takes_only_the_waiting_claim() {
        let c = FigureClaims::default();
        assert!(!c.take("nope"));
        let a = c.open();
        assert!(c.take(&a));
        assert_eq!(c.waiting(), None);
    }
}
