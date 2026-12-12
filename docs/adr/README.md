# Architecture Decision Records

Each ADR records one decision: context, decision, trade-offs, consequences.
Status values: `Accepted`, `Accepted (deviates from SPEC baseline)`, `Superseded by ADR-NNN`.
An ADR is written **before** code that depends on it. Changing a decision means a new ADR that supersedes the old one.

| ADR | Title | Status |
| --- | --- | --- |
| [001](ADR-001-desktop-shell-and-workspace.md) | Desktop shell (Tauri 2) and Rust/TS workspace layout | Accepted |
| [002](ADR-002-frontend-stack.md) | Frontend stack: Svelte 5 + Vite + Tailwind v4 (reset theme) | Accepted |
| [003](ADR-003-visual-math-editor.md) | Visual math editor: Tiptap 3 + MathLive with a custom Hungarian ribbon | Accepted |
| [004](ADR-004-canonical-math-and-normalizer.md) | Canonical math representation and the Hungarian normalizer (`math-core`) | Accepted |
| [005](ADR-005-storage-schema-and-search.md) | Storage: SQLite schema, `sources` registry, accent-folding FTS5 | Accepted |
| [006](ADR-006-problem-pack-format.md) | Problem Pack format v1 (`*.hahnpack.zip`) and importer | Accepted |
| [007](ADR-007-group-b-verification.md) | Group B mathematical sanity verification: pure-Rust structured verifier | Accepted |
| [008](ADR-008-export-typst-and-ooxml.md) | Export: embedded Typst library + native OOXML/OMML writer | Accepted (deviates from SPEC baseline) |
| [009](ADR-009-ai-router-and-models.md) | Provider-agnostic dual-tier AI router and default models | Accepted (rev. 4) |
| [010](ADR-010-telegram-capture-inbox.md) | Telegram Capture Bridge and the Capture Inbox protocol | Accepted |
| [011](ADR-011-image-preprocessing.md) | Local handwriting image preprocessing | Accepted |
| [012](ADR-012-legacy-docx-import.md) | Legacy teacher `.docx` import (pure Rust) | Accepted |
| [013](ADR-013-visual-design-tokens.md) | Visual design system tokens ("Crisp Paper & Ink") | Accepted |
| [014](ADR-014-verification-harness.md) | Verification harness, Stop hook and CI | Accepted |
| [015](ADR-015-app-service-layer-and-content-model.md) | Application service layer, dev bridge, content document model | Accepted |
| [018](ADR-018-header-designer-and-document-types.md) | Header designer and custom document types | Accepted |
| [019](ADR-019-answer-spaces-per-sub-part.md) | Answer spaces per sub-part and the answer-space editor | Accepted |
| [021](ADR-021-figure-engine-v2.md) | Figure engine v2: new diagram kinds without changing the old ones | Accepted |
| [022](ADR-022-statistics-and-chart-conventions.md) | Statistics module and chart conventions | Accepted (quartile method to confirm) |
| [023](ADR-023-geometry-construction-scene.md) | Plane geometry construction scene | Accepted |
| [024](ADR-024-erettsegi-paper-identity-dedup-merge.md) | Érettségi paper identity, source codes, duplicate detection and merge | Accepted |
| [025](ADR-025-topic-tree.md) | Topic tree (témakörfa) | Accepted |
| [026](ADR-026-text-wrap-around-figures.md) | Wrapping text around figures and images | Accepted (block-level wrap, after spike) |
| [027](ADR-027-answer-spaces-v2.md) | Answer spaces v2: figure blanks, tables, choice/true-false, answer keys | Accepted |
| [028](ADR-028-figure-captions-and-rows.md) | Figure captions and figure rows | Accepted |
| [029](ADR-029-word-import-ai-review.md) | AI review pass for Word imports (token-sparing edit plans) | Accepted |
| [030](ADR-030-word-import-figures-tables-drawings.md) | Word import: displayable figures, real tables, drawn shapes, typed formulas | Accepted |
| [031](ADR-031-figure-from-photo-placeholder.md) | „Ábra fotóról”: a placeholder that takes the next Telegram photo as an editable figure | Accepted |
| [032](ADR-032-variant-figures-and-question-type.md) | AI new versions: every figure feature, figures that change with the data, the same question type | Accepted |

Research note (2026-11-28): crate/npm versions were checked live against crates.io and the npm registry.
AI model IDs and prices in ADR-009 were first taken from search results (official docs hosts were unreachable from the build
sandbox) and then **verified against the official APIs by the product owner** (ADR-009 revision 3).
