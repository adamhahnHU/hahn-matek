//! `hm-math-core` — the single source of truth for mathematical rules in Hahn-Matek.
//!
//! * [`notation`]: Hungarian NAT 2020 notation normalizer & linter (SPEC §3.1, ADR-004).
//! * [`verify`]: deterministic Group B ("B Csoport") sanity verifier (SPEC §5.6, ADR-007).
//!
//! No other crate and no UI component may re-implement these rules.

pub mod notation;
pub mod verify;
