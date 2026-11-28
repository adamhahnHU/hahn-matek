# Hahn-Matek — Project Instructions

## Source of Truth
- Read `SPEC.md` for all product requirements, Hungarian NAT 2020 math invariants, relational Book Source schema, two-part architecture contracts (Desktop Studio + Telegram Capture Bridge), UI visual exclusions, and verification gates.
- Record every major architectural or library decision in `docs/adr/ADR-NNN-<slug>.md` before writing code that depends on it.

## Non-Negotiable Rules
- Zero raw LaTeX exposed to the teacher in standard UI workflows (`SPEC.md` INV-01).
- All UI copy, tooltips, empty states, and errors MUST be idiomatic Hungarian (`hu-HU`). Never leak developer jargon (`JSON`, `SQLite`, `LaTeX`, `OMML`, `API 500`) into user-facing text.
- Enforce Hungarian math notation (`3{,}5`, `\operatorname{tg}`, `\operatorname{ctg}`, `\cdot`, semicolon coordinates `$P(x; y)$`) through the shared deterministic normalizer—never rely on ad-hoc regex scattered across UI components.
- Never silently accept AI-generated "B Csoport" problems without running the deterministic math sanity verifier.
- Do NOT build the multi-hundred-page textbook PDF OCR/seeding pipeline during core Phases 0-4; implement the relational `sources` registry and `*.hahnpack.zip` Bulk Problem Pack Importer (`SPEC.md` Section 8) so textbook seeding plugs in cleanly later.
- Follow `SPEC.md` Section 7.2 strictly for UI craft (no cream/beige washes, no purple gradients, no pill-button spam, no icon-only mystery buttons).

## Verification Commands
<!-- Claude: populate exact workspace commands here at the end of Phase 0 -->
- Workspace tests: `TBD`
- Typecheck & lint: `TBD`
- Rust checks: `TBD`
- Export E2E gate (Typst PDF + `.docx` OMML): `TBD`

## Workflow Conventions
- Prefer parallel subagents when working on decoupled modules (e.g., `math-core` normalizer/verifier, Parametric SVG Diagram Studio, Dual-Pane UI, Typst/OMML Exporter, and Telegram Capture Bridge).
- After completing each milestone, spawn a fresh-context Reviewer subagent to audit the diff and UI screenshots directly against `SPEC.md`.