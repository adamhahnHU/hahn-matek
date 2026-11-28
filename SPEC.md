---
project: Hahn-Matek (High School Math Problem Bank & Exam Builder)
spec_format: Agentic Behavioral & Architecture Specification (SDD v2026)
spec_mode: spec-anchored
target_agents: Claude Code (Claude Opus 5.5 + Subagents)
system_parts:
  - Part 1: Hahn-Matek Desktop Studio (Windows Local-First Desktop App)
  - Part 2: Hahn-Matek Telegram Capture Bridge (Legacy-Android Companion & Ingestion)
deferred_workstream:
  - Standalone Multi-Hundred-Page Hungarian Textbook PDF Seeding Pipeline (post-core)
language_ui: Hungarian (hu-HU)
language_code_and_docs: English
last_updated: 2026-11-28

---

# Hahn-Matek — System Specification (`SPEC.md`)

> **How to read this document (Agent Contract):**
> This is an **outcome-oriented behavioral and architectural specification**, not a rigid waterfall FRS.
>
> - Sections marked **Hard Invariant (`MUST` / `MUST NOT`)** are non-negotiable domain and UX laws.
> - Sections marked **Agent Autonomy Zone** explicitly authorize you to research current late-2026 libraries, crates, APIs, and architectural patterns, propose superior alternatives, and document your decisions in `docs/adr/ADR-NNN-<slug>.md` before implementation.
> - Nothing is considered complete until it passes the **Deterministic Verification Gates** in Section 10.

---

## 1. Executive Charter, Persona & Operational Reality

### 1.1 Core Mission

Build a dedicated, offline-capable, two-part desktop-and-mobile-capture software suite for a veteran Hungarian high school mathematics teacher. The system replaces hours of fragile manual formatting in Microsoft Word when assembling problem sheets (*gyakorló feladatsorok*), chapter tests (*témazáró dolgozatok*), parallel exam variants (*A/B csoport*), and model solutions (*modellmegoldások*)—while strictly honoring the teacher's existing mental models.

### 1.2 Target User Profile (Design Anchor)

Every architectural and UI decision must pass the "Veteran Math Teacher Test":

- **Tech Familiarity:** Non-tech-savvy. Relies on established visual muscle memory rather than keyboard shortcuts, CLI tools, Markdown, or LaTeX syntax.
- **Mental Models:**
  - **Total Commander Paradigm:** Source library on the left pane, active document canvas on the right pane, explicit directional transfer buttons (`+ ÁTMÁSOLÁS A LAPRA >>`) alongside optional drag-and-drop.
  - **Microsoft Word Equation Editor Paradigm:** Visual, point-and-click palette buttons inserting dotted placeholder boxes (fractions, roots, exponents, Greek letters, operators) navigated by mouse click or arrow keys.
- **Friction Sensitivity:** Extreme. Exposing raw LaTeX, file paths, JSON errors, API status codes, or nested configuration modals will cause immediate abandonment.
- **Single-User Scope:** Local workstation deployment for one teacher.

### 1.3 Hardware & Environment Constraints

- **Primary Workstation:** Windows laptop with an older CPU (memory- and startup-sensitive) and an **ultrawide screen aspect ratio** (wider than 16:9).
- **Network Connectivity:** Moderate home internet (~50 Mbps). Searching, browsing, editing, diagram drawing, PDF printing, and `.docx` export **MUST** function 100% offline. Internet access is reserved strictly for on-demand AI API calls and Telegram Bot polling.
- **Mobile Capture Device:** Legacy Android smartphone (**OnePlus 7 Pro** on older Android). Must **NOT** require sideloaded APKs, Google Play publishing, native camera API maintenance, or fragile local firewall/TLS setup.

### 1.4 Explicit Anti-Goals & Phased Scope Boundaries (Out of Core Build)

Do **NOT** build any of the following in the core build (Phases 0–4):

- **Multi-hundred-page textbook PDF ingestion / bulk OCR seeding pipeline:** Explicitly separated into a **standalone post-core workstream** (Section 8). In the core build, implement only the structured **Book Source Registry** and the **Bulk Problem Pack Import Contract** (`*.hahnpack.zip` / `problems.jsonl`) so the future seeding pipeline plugs in cleanly once the application is complete and verified.
- **Local LAN Web App / PWA mobile server:** Deferred to future backlog—Part 2 uses the **Private Telegram Bot Bridge** exclusively (plus local desktop image drag-and-drop), avoiding Windows firewall and legacy Android Chrome HTTP camera quirks.
- Multi-user authentication, RBAC, login screens, or cloud-hosted SaaS databases.
- Native Android/iOS mobile binaries (Kotlin/Java/Flutter/React Native).
- Student-facing online quiz portals or automated student grading/LMS integrations.
- Rigid exam point-rubric policing (e.g., forcing "1 point for formula, 2 points for substitution").
- Telemetry, analytics dashboards, or SaaS onboarding wizards.

---

## 2. Hard Invariants vs. Agent Autonomy Zones

### 2.1 Non-Negotiable Hard Invariants (`MUST` / `MUST NOT`)

| ID         | Domain                 | Invariant Rule                                               |
| ---------- | ---------------------- | ------------------------------------------------------------ |
| **INV-01** | Math Ergonomics        | The teacher **MUST NEVER** be required to read, type, or debug raw LaTeX syntax in normal workflows. All math editing happens visually via click-to-insert templates and interactive placeholder boxes. |
| **INV-02** | Hungarian Notation     | Every mathematical expression across OCR ingestion, visual editing, AI generation, PDF export, and `.docx` export **MUST** enforce Hungarian NAT 2020 typographical rules (Section 3.1). |
| **INV-03** | Local Sovereignty      | All problem records, book sources, solutions, exams, and metadata **MUST** persist locally in a single SQLite database file (plus local media assets folder) with zero mandatory cloud dependency. |
| **INV-04** | Offline Core           | Search, filter, edit, parametric diagram creation, Typst A4 PDF generation, and Pandoc `.docx` export **MUST** work completely offline. |
| **INV-05** | Word Safety Valve      | Exported `.docx` files **MUST** contain native editable Microsoft Word equations (OMML `<m:oMath>`), never rasterized formula screenshots or broken plain text. |
| **INV-06** | Didactic Soundness     | AI-generated "B Csoport" variants **MUST** pass deterministic mathematical sanity checks (valid domains, triangle inequalities, clean roots where required) before entering the B-Group tab. |
| **INV-07** | Zero Native Mobile App | Part 2 (Mobile Capture Bridge) **MUST** operate via the Private Telegram Bot channel (locked strictly to the teacher's `telegram_user_id`), requiring zero native Android APK installation or LAN firewall configuration. |
| **INV-08** | Lightweight Footprint  | Part 1 **MUST** launch rapidly and remain lean in RAM/CPU on older Windows hardware (native desktop shell such as Tauri v2 + WebView2, avoiding bloated Electron runtimes). |
| **INV-09** | Full Hungarian UI      | Every user-visible label, button, tooltip, toast, empty state, and error message **MUST** be natural, idiomatic Hungarian—free of untranslated English or developer jargon. |
| **INV-10** | Print Fidelity         | A4 PDF output **MUST** compile locally in sub-second time with clean Hungarian school exam typography, 20 mm margins, and crisp vector diagrams suitable for black-and-white school photocopiers. |
| **INV-11** | Seeding-Ready Schema   | Book sources and problem citations **MUST** be modeled relationally (`sources` registry + per-problem `source_id` & `source_ref`), and Part 1 **MUST** expose a deterministic Bulk Problem Pack importer so future multi-hundred-page Hungarian textbook seeding drops in without schema migrations. |

### 2.2 Explicit Agent Autonomy Zones (Research, Propose & Decide)

You are explicitly encouraged to search current late-2026 documentation, evaluate trade-offs, and choose superior engineering solutions in these zones. Log every major architectural decision in `docs/adr/ADR-NNN-<title>.md`:

1. **Frontend Framework & State Architecture:** Baseline suggests React or Svelte + Tailwind CSS inside Tauri v2. Choose whichever modern 2026 stack (e.g., Svelte 5 runes, React 19, Solid, headless primitives) produces the cleanest, lowest-RAM, bug-free integration with MathLive + Tiptap and the SVG diagram studio.
2. **Visual Math Editor Wiring:** Baseline suggests **MathLive** embedded inside **Tiptap (ProseMirror)**. Verify the latest 2026 versions/APIs and design the cleanest node-view synchronization, clipboard handling, and custom Hungarian virtual toolbar palette.
3. **Mathematical Verification Engine (SymPy vs. Rust CAS vs. Hybrid):** Evaluate whether an embedded Rust symbolic math crate, a bundled lightweight Python/SymPy sidecar, a WASM CAS engine, or a structured Rust+WASM verifier gives the best reliability and zero-install Windows UX for "B Csoport" sanity validation.
4. **Legacy Teacher `.docx` Import:** Research the cleanest zero-install local parser (e.g., pure Rust `.docx`/OMML XML parser) for importing the teacher's existing short Word exam files without requiring external Python installations.
5. **AI Model IDs & Provider Abstraction:** Implement a **provider-agnostic dual-tier router** configured via local settings. Research and set sensible late-2026 default model IDs (e.g., DeepSeek V4.1 Flash / Gemini 3.5 Flash-Lite for Tier 1; DeepSeek V4 Pro / Claude Sonnet 5.5 / Gemini 3.8 Flash for Tier 2), ensuring models, base URLs, and API keys are effortlessly swappable in Settings.
6. **Telegram Bot Polling & Image Preprocessing:** Design resilient Rust long-polling (`getUpdates` offset persistence, album `media_group_id` grouping, exponential backoff on offline/sleep resume) and clean local Rust image contrast/background-whitening preprocessing for handwritten phone photos.
7. **Visual Craft & Component Polish:** Within the layout structure and visual anti-pattern guardrails (Section 7), you have full creative ownership over typography pairing, spacing scale, color tokens, subtle micro-interactions, and print stylesheet elegance.

---

## 3. Domain Specification: Hungarian High School Mathematics (NAT 2020)

The mathematical engine, taxonomy, AI prompts, visual editor, and export pipelines must align with Hungary's **NAT 2020** curriculum and the **Kétszintű Érettségi Vizsga** (Oktatási Hivatal).

### 3.1 Typographical & Notational Enforcement Rules

Implement a shared deterministic **Hungarian Math Normalizer & Linter** module used across OCR outputs, AI outputs, editor serialization, Problem Pack imports, and exporters:

| Concept                    | Hungarian Standard (`MUST USE`)                              | Forbidden Forms (`MUST REJECT / NORMALIZE`)               |
| -------------------------- | ------------------------------------------------------------ | --------------------------------------------------------- |
| **Decimal separator**      | Comma: `$3{,}5$`, `$0{,}25$`                                 | Period: `$3.5$`, `$0.25$`                                 |
| **Tangent / Cotangent**    | `$\operatorname{tg}(x)$`, `$\operatorname{ctg}(x)$`          | `$\tan(x)$`, `$\cot(x)$`                                  |
| **Multiplication**         | Centered dot: `$a \cdot b$`, `$2 \cdot 3$`                   | Asterisk (`*`) or cross (`$\times$`) in scalar arithmetic |
| **Division**               | Spaced colon (`$12 : 4$`) or vertical fraction (`$\frac{a}{b}$`) | Slash (`12/4`) in formal equations unless inline text     |
| **Coordinates**            | Semicolon separator: `$P(3{,}5;\ -2)$`                       | Comma separator: `$P(3.5, -2)$`                           |
| **Vectors**                | Overhead arrow: `$\vec{v}$`, `$\overrightarrow{AB}$`         | Boldface-only `$\mathbf{v}$`                              |
| **Number sets**            | `$\mathbb{N}, \mathbb{Z}, \mathbb{Q}, \mathbb{R}$`           | Plain text `N, Z, Q, R`                                   |
| **Intervals**              | Closed `$[a; b]$`, Open `$]a; b[$` or `$(a; b)$` (semicolon separator!) | Comma-separated `[a, b]`                                  |
| **Angles & Units**         | `$30^\circ$`, spaced SI units `$10\text{ cm}$`, `$5\text{ m}^2$` | Unspaced `10cm`                                           |
| **Inequality / Relations** | `$\le, \ge, \neq, \approx, \pm, \in$`                        | ASCII `<=`, `>=`, `!=`, `+-`                              |

*Note on Editor/Export Bridge:* Internal canonical math representation should be clean normalized LaTeX (with deterministic AST/parser transforms into Typst math syntax and Pandoc/OMML syntax, preserving Hungarian decimal commas `{,}`, `tg`, `ctg`, and semicolons).

### 3.2 Pedagogical Taxonomy (5 Official NAT 2020 Branches)

1. **Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok**
   - *Subtopics:* Részhalmazok, halmazműveletek (metszet, unió, különbség, komplementer), Venn-ábrák, logikai műveletek, permutáció, variáció, kombináció, skatulya-elv, egyszerű gráfok.
2. **Számelmélet és algebra**
   - *Subtopics:* Oszthatóság, prímfelbontás, lnko / lkkt, hatványozás, gyökvonás, logaritmus azonosságai, első- és másodfokú egyenletek/egyenlőtlenségek, egyenletrendszerek, törtes, négyzetgyökös, abszolútértékes, exponenciális és logaritmikus egyenletek.
3. **Függvények és az analízis elemei**
   - *Subtopics:* Függvénytranszformációk, értelmezési tartomány, értékkészlet, lineáris, másodfokú, négyzetgyök-, abszolútérték-, exponenciális, logaritmus- és szögfüggvények, számtani és mértani sorozatok, kamatoskamat-számítás, *(Emelt/Fakt)* differenciál- és integrálszámítás elemei.
4. **Geometria, trigonometria és koordinátageometria**
   - *Subtopics:* Háromszögek, négyszögek, sokszögek nevezetes vonalai és területe, Pitagorasz-tétel, Thálész-tétel, hasonlóság, szögfüggvények derékszögű és általános háromszögben (szinusz-, koszinusztétel), térgeometria (hasáb, henger, gúla, kúp, gömb), vektorok, egyenes egyenlete, kör egyenlete.
5. **Valószínűségszámítás és statisztika**
   - *Subtopics:* Statisztikai mutatók (átlag, medián, módusz, szórás), diagramok, klasszikus valószínűségi modell, feltételes valószínűség, binomiális eloszlás *(Emelt)*.

### 3.3 Structured Source Registry (`sources`) & Problem Metadata Schema

To cleanly support future multi-hundred-page Hungarian textbook seeding alongside custom teacher materials, model **Sources (Books & Collections)** as first-class records:

**`sources` Table (Book / Collection Registry):**

- `id`: Stable slug/UUID (e.g., `sokszinu-mat-10`, `oh-erettsegi-kozep`, `sajat-feladatok`).
- `title`: Official display title (e.g., *"Sokszínű Matematika 10."*, *"Matematika feladatgyűjtemény I."*, *"Oktatási Hivatal – Érettségi feladatsorok"*, *"Saját feladatok"*).
- `short_label`: Compact badge label for problem cards (e.g., *"Sokszínű 10."*, *"Érettségi"*, *"Saját"*).
- `category`: `tankonyv` ("Tankönyv") | `feladatgyujtemeny` ("Feladatgyűjtemény") | `erettsegi` ("Érettségi") | `sajat` ("Saját / Kézzel írt") | `egyeb` ("Egyéb").
- `authors`: Optional authors/publisher string (e.g., *"Ábrahám Gábor – Mozaik Kiadó"*).
- `grade_hint`: Optional grade (`9` | `10` | `11` | `12` | `null` for multi-grade collections).
- `edition_year`: Optional edition/year note.
- `isbn`: Optional ISBN or catalog code.
- *UI Management:* Simple `[ Források / Könyvek kezelése ]` panel in Settings (and quick "+ Új könyv" option inside source dropdowns) so the teacher can add specific Hungarian textbooks anytime, and filter the Problem Bank by book cleanly.

**`problems` Table (Canonical Problem Record):**

- `id`: Stable numeric display ID (`#1042`) + UUID for safe pack import/dedup.
- `evfolyam`: Grade level (`9` | `10` | `11` | `12`).
- `szint`: Educational tier (`kozepszint` ["Középszint"] | `emelt` ["Emelt / Fakt"]).
- `temakor_fo`: Enum of the 5 NAT 2020 branches.
- `temakor_al`: Granular subtopic string (autocomplete backed by seeded NAT 2020 list + custom entries).
- `nehezseg`: Integer `1..5`:
  - `1` (*Alap*): Definition check / Érettségi Part I warm-up (~2 pts).
  - `2` (*Közepes*): Standard curriculum drill.
  - `3` (*Összetett közép*): Multi-step Érettségi Part II/A (~4–6 pts).
  - `4` (*Nehéz / Érettségi B*): Complex multi-part Érettségi Part II/B (~12–17 pts).
  - `5` (*Verseny / Mély fakt*): Arany Dániel / OKTV level.
- `tipus`: `gyakorlo` ("Gyakorló feladat") | `temazaro` ("Témazáró feladat") | `beugro` ("Beugró").
- `source_id`: Foreign key to `sources.id` (nullable for ad-hoc notes).
- `source_ref`: Specific location inside that book/collection (e.g., *"145. oldal / 8. feladat"*, *"2024. május II/13"*, *"324. feladat"*).
- `chapter_hint`: Optional textbook chapter name (e.g., *"III. Másodfokú egyenletek"*), indexed for filtering after future book seeding.
- `ajanlott_pontszam`: Optional default point value (used for live exam point counter).
- `cimkek`: User-defined custom tags (e.g., *"2026/27 Ősz"*, *"Javító"*, *"10.B"*).
- `content_doc`: Structured rich-text JSON (Tiptap/ProseMirror AST containing inline/display normalized math nodes + diagram references).
- `plain_text_fts`: Denormalized accent-folded searchable text for FTS5.
- `solution_doc`: Optional structured master solution (`Modellmegoldás`).
- `diagrams`: Array of attached diagram descriptors (either parametric SVG spec JSON or local raster/vector asset path).
- `content_hash`: Normalized fingerprint for deduplication across future bulk imports.

---

## 4. Two-Part System Architecture & Integration Contract

The system consists of **two cleanly decoupled software parts** communicating over a single deterministic **Capture Inbox Contract**:

~~~~text
+------------------------------------------------------------------------------+
|                  PART 1: HAHN-MATEK DESKTOP STUDIO (Windows)                 |
|                                                                              |
|  +------------------------------------------------------------------------+  |
|  |                     Tauri v2 Native Desktop Shell                      |  |
|  |  +------------------------------+  +--------------------------------+  |  |
|  |  | Left Pane:                   |  | Right Pane:                    |  |  |
|  |  | Feladatbank Explorer         |  | Document Builder & Editor      |  |  |
|  |  | - SQLite FTS5 Search/Filter  |  | - Tabs: [A] [B] [Megoldas]     |  |  |
|  |  | - Book Source Filter         |  | - Visual Math Ribbon (MathLive)|  |  |
|  |  | - Inbox Drawer (from Part 2) |  | - Parametric SVG Diagram Studio|  |  |
|  |  | - Problem Pack & .docx Import|  | - Smartboard Projection Mode   |  |  |
|  |  +--------------+---------------+  +---------------+----------------+  |  |
|  |                 |                                  |                   |  |
|  |                 v                                  v                   |  |
|  |    Local SQLite + Media Store        Dual-Tier AI + Sanity Verifier    |  |
|  |    (%APPDATA%/HahnMatek/)            Typst PDF + Pandoc OMML (.docx)   |  |
|  +-----------------^----------------------------------+-------------------+  |
|                    |  Unified Capture Inbox Contract  |                      |
|                    |  (Telegram Bot Long-Polling +    |                      |
|                    |   Desktop Photo Drop)            |                      |
+--------------------+----------------------------------+----------------------+
                     |                                  |
       +-------------+--------------+                   v
       | PART 2: TELEGRAM CAPTURE   |         +-------------------+
       | BRIDGE (OnePlus 7 Pro)     |         | A4 Print (PDF)    |
       | - Private @HahnMatekBot    |         | Editable .docx    |
       | - Single & Album Batches   |         | Smartboard Mode   |
       | - Works at Home & School   |         +-------------------+
       +----------------------------+

   [ Separate Post-Core Workstream: Multi-Hundred-Page Hungarian Textbook PDF ]
   [ Seeding Pipeline  --->  outputs *.hahnpack.zip  --->  Part 1 Importer    ]
~~~~

### 4.1 Inter-Part Integration Contract (Capture Inbox Protocol)

Telegram Bot updates (and local photo drops in Desktop) feed into the **exact same internal Rust Inbox Ingestion Service** in Part 1:

~~~~json
{
  "job_id": "uuid-v7",
  "idempotency_key": "telegram:<chat_id>:<message_id> | sha256:<bytes>",
  "source": "telegram_bot | desktop_file_drop",
  "batch_id": "optional-telegram-media-group-id",
  "received_at": "2026-11-28T16:40:00Z",
  "teacher_hint": "optional Telegram caption e.g. '10.b geometriai TZ'",
  "raw_image_path": "assets/inbox/<job_id>_raw.jpg",
  "enhanced_image_path": "assets/inbox/<job_id>_enhanced.png",
  "status": "received | preprocessed | ocr_running | awaiting_review | committed | discarded | failed",
  "ocr_result": {
    "statement_blocks": [],
    "detected_diagrams": [
      { "bbox_norm": [0.1, 0.45, 0.85, 0.9], "cropped_asset_path": "assets/inbox/<job_id>_fig1.png" }
    ],
    "suggested_metadata": {
      "evfolyam": 10,
      "szint": "kozepszint",
      "temakor_fo": "geometria",
      "temakor_al": "Szinusztetel",
      "nehezseg": 3,
      "tipus": "temazaro"
    },
    "confidence": 0.94,
    "notation_warnings": []
  },
  "error_message_hu": null
}
~~~~

**Protocol Guarantees:**

1. **Idempotency & Offset Durability:** Telegram `update_id` offset is persisted atomically in SQLite; restarting the laptop never re-ingests already processed photos and never drops photos sent while the laptop was asleep at home.
2. **Offline Resilience:** When offline, Telegram gracefully buffers messages on Telegram's servers (up to 24h+) until the laptop reconnects, while local desktop photo drops store locally (`status: "preprocessed"`) with a `[ Feldolgozás AI-val, ha lesz internet ]` retry button.
3. **Native Windows Notification:** Upon completing OCR for an incoming Telegram photo, Part 1 triggers a native Windows Toast Notification: *"Új feladat érkezett Telegramról — megtekintés a Beérkezett fotók között."*

---

## 5. Software Part 1: Hahn-Matek Desktop Studio

### 5.1 Local Storage, Search & Data Sovereignty

- **Database Location:** `%APPDATA%/HahnMatek/matek.db` (SQLite WAL mode enabled for crash safety and concurrent background Telegram polling).
- **Asset Directory:** `%APPDATA%/HahnMatek/assets/` (cropped diagrams, handwritten photo captures, generated SVGs, imported book illustrations).
- **Hungarian Accent-Insensitive FTS5 Search:** Queries must match regardless of Hungarian diacritics or casing (e.g., typing `diszkriminans` matches `diszkrimináns`; `szogfuggveny` matches `szögfüggvény`; `terfogat` matches `térfogat`), returning sub-50ms results even when scaled to 20,000+ seeded textbook problems.
- **Starter Seed Dataset:** Bundle a curated starter database of **25–40 authentic, high-quality Hungarian high school math problems** spanning Grades 9–12, all 5 NAT 2020 branches, both levels, with worked-out solutions, parametric SVG diagrams, and starter book source placeholders (e.g., *Saját feladatok*, *Oktatási Hivatal – Érettségi*, *Példa tankönyv*) so the teacher can explore, build, print, and export on minute one—before the separate textbook seeding workstream runs.
- **Safety Backup:** One-click `[ Biztonsági mentés exportálása (.zip) ]` and `[ Visszaállítás ]` in Settings bundling `matek.db` + `assets/`.

### 5.2 Left Pane: Feladatbank Explorer (Source Pane)

Inspired by Total Commander's left pane—fast scanning, zero ambiguity, immediate transfer:

~~~~text
+-------------------------------------------------------------------+
| FELADATBANK (Bal oldal)         [ Beérkezett fotók (2) ] [Teljes] |
+-------------------------------------------------------------------+
| [ Keresés szövegre, tételre, forrásra...                      ]   |
|                                                                   |
| Évfolyam: [ MIND ] [ 9. ] [ 10. ] [ 11. ] [ 12. ]                 |
| Szint:    [ MIND ] [ Középszint ] [ Emelt / Fakt ]                |
| Témakör:  [ Geometria és trigonometria                        v ] |
| Nehézség: [ * ] [ ** ] [ *** ] [ **** ] [ ***** ]                 |
| Könyv /   [ Összes forrás / Sokszínű Mat. 10.                 v ] |
| Forrás:                                                           |
+-------------------------------------------------------------------+
| Találatok: 128 feladat            [ + Új feladat ] [ Importálás ] |
|                                                                   |
| +---------------------------------------------------------------+ |
| | [ ] #1042 | 10. évf | Geometria | **--- | 4 pont              | |
| | Egy derékszögű háromszög átfogója c = 10 cm, egyik            | |
| | hegyesszöge alpha = 30 deg. Számítsd ki a befogók hosszát!    | |
| | Forrás: Sokszínű 10. — 145/8   [ Kis ábra előnézet ]          | |
| | [ Részletek / Megoldás v ]        [ + ÁTMÁSOLÁS A LAPRA >> ]  | |
| +---------------------------------------------------------------+ |
|                                                                   |
| [ Kijelöltek átmásolása (3) >> ]                                  |
+-------------------------------------------------------------------+
~~~~

**Behavioral Requirements:**

- **Dual Transfer Mechanisms:** Every card features a prominent, unmistakable `[ + ÁTMÁSOLÁS A LAPRA >> ]` button AND supports drag-and-drop onto the right pane (plus checkbox multi-select batch transfer).
- **In-Place Card Expansion:** Clicking a card header or `[ Részletek / Megoldás ]` smoothly expands the full problem statement, full-size diagram preview, book source + page/exercise reference, tags, and stored model solution without opening a disruptive modal.
- **Virtualized List Performance:** Design the Problem Bank list with virtual scrolling from day one so scrolling remains silky smooth at 60fps even after thousands of problems are seeded from Hungarian textbooks later.
- **Fullscreen Archive Mode (`[ Teljes ]`):** Temporarily expands the Left Pane to 100% width for rapid browsing, filtering, and tagging, with a single click returning to dual-pane split.
- **Deduplication Indicator:** When creating or importing a problem whose normalized text closely matches an existing bank entry, show a gentle Hungarian notice (*"Hasonló feladat már szerepel a bankban (#1042)"*) with options to keep or skip.

### 5.3 Right Pane: Document Builder & Visual Math Editor (Target Pane)

~~~~text
+-------------------------------------------------------------------+
| SZERKESZTŐ ÉS ELŐNÉZET (Jobb oldal)   [ Osztott nézet ] [ Teljes] |
+-------------------------------------------------------------------+
| Fülek: [ (A) Csoport (Aktív) ] [ (B) Csoport ] [ Modellmegoldás ] |
+-------------------------------------------------------------------+
| Cím:    [ 10.B - Másodfokú egyenletek és geometria TZ          ]  |
| Típus:  (o) Témazáró dolgozat     ( ) Gyakorló feladatsor         |
| Fejléc: [x] Név  [x] Osztály  [x] Dátum  [x] Csoport  | 40 pont   |
+-------------------------------------------------------------------+
| 1. Feladat   (6 pont)                      [ Fel ^ ] [ Le v ]     |
|    Oldd meg az alábbi egyenletet a valós számok halmazán:         |
|    3x^2 - 5x + 2 = 0                                              |
|    [ Szerkesztés ] [ + Ábra ] [ B-verzió újragenerálása ] [Törlés]|
+-------------------------------------------------------------------+
| [ + Üres feladat hozzáadása ]  [ + Kép beszúrása ] [ Ponthatárok ]|
+-------------------------------------------------------------------+
| Műveletek:                                                        |
| [ B Csoport Generálása (AI) ]     [ Modellmegoldás Készítése ]    |
| [ Nyomtatás / PDF (Typst) ]       [ Mentés Wordként (.docx) ]     |
+-------------------------------------------------------------------+
~~~~

**Behavioral Requirements:**

- **Document Types & Standardized Headers:**
  - *Témazáró dolgozat:* Renders the authentic Hungarian school exam header:
    $$\text{Név: }\underline{\hspace{4cm}}\quad\text{Osztály: }\underline{\hspace{1.5cm}}\quad\text{Dátum: }\underline{\hspace{2.5cm}}\quad\text{Csoport: }\mathbf{A}$$
  - *Gyakorló feladatsor:* Clean title, topic subtitle, and optional date without student-name blank lines.
- **Intelligent Auto-Numbering:** Adding, deleting, or reordering exercises via `[ Fel ]` / `[ Le ]` or drag-and-drop automatically renumbers top-level tasks (`1.`, `2.`, `3.`) and sub-parts (`a)`, `b)`, `c)`).
- **Point-and-Click Visual Equation Editor (MS Word Ribbon Paradigm):**
  - Clicking inside any equation (or clicking `[ + Képlet ]`) anchors a clear, large-target visual **Matematikai Eszköztár** (never obstructing the equation being edited) organized into logical groups:
    1. **Szerkezetek:** `[ Tört ]` ($\frac{\square}{\square}$), `[ Gyök ]` ($\sqrt{\square}$), `[ n-edik gyök ]` ($\sqrt[\square]{\square}$), `[ Hatvány ]` ($\square^{\square}$), `[ Alsó index ]` ($\square_{\square}$), `[ Abszolútérték ]` ($|\square|$), `[ Zárójel ]` ($(\square)$), `[ Egyenletrendszer ]` (left brace stack).
    2. **Függvények & Jelölések:** `$\operatorname{tg}$`, `$\operatorname{ctg}$`, `$\sin$`, `$\cos$`, `$\log$`, `$\lg$`, `$\ln$`, `$\vec{v}$`, `$\overrightarrow{AB}$`.
    3. **Görög betűk:** `$\alpha, \beta, \gamma, \delta, \varepsilon, \pi, \varphi, \omega$`.
    4. **Műveletek, Relációk & Halmazok:** `$\cdot, :, \pm, =, \neq, \approx, <, >, \le, \ge, \in, \notin, \subset, \cup, \cap, \setminus, \mathbb{N}, \mathbb{Z}, \mathbb{Q}, \mathbb{R}, \emptyset, \infty, ^\circ$`.
  - Typing a decimal period `.` inside a number automatically normalizes to Hungarian decimal comma `{,}` in the math field.
  - Clicking directly into dotted placeholder boxes moves focus cleanly; arrow keys traverse slots intuitively.
- **Ultrawide Multi-Document Workspace:**
  - Default view: Tabs (`[ (A) Csoport ]`, `[ (B) Csoport ]`, `[ Modellmegoldás ]`).
  - One-click `[ Osztott összehasonlítás ]` toggle displays **A Csoport** and **B Csoport** side-by-side in the Right Pane (ideal on ultrawide monitors) with synchronized scrolling and difficulty parity indicators.
- **Live Point Counter & Optional Grading Scale Dialog (`[ Ponthatárok ]`):**
  - Displays live total points across the sheet (e.g., *Összesen: 40 pont*).
  - Optional grading-curve modal computes Hungarian 1–5 grade thresholds from customizable percentages (default: 0–39% = 1, 40–54% = 2, 55–69% = 3, 70–84% = 4, 85–100% = 5) and can optionally append a clean grading table footer to the teacher's solution sheet.
- **Workspace Persistence:** Active worksheet drafts auto-save locally to SQLite (`worksheets` table) so closing the laptop mid-edit never loses work; teachers can also open/duplicate past tests from a simple `[ Korábbi dolgozatok ]` drawer.

### 5.4 Comprehensive Figure & Diagram Engine

Geometry, trigonometry, functions, and sets account for 35–45% of Hungarian exam points. Support all three diagram pathways cleanly:

1. **Pathway 1 — Imported Figures (`.docx` & Future Textbook Problem Packs):** Embedded vector/raster figures saved locally in `%APPDATA%/HahnMatek/assets/` and bound cleanly to the problem card.
2. **Pathway 2 — Handwritten Photo Diagrams (Telegram Capture / Desktop Photo Drop):** Vision API detects diagram bounding boxes, crops them, applies contrast/background-whiten cleanup (removing lined-paper grid/shadows so it prints crisply in B&W), and attaches them.
3. **Pathway 3 — Built-In Parametric SVG Diagram Studio (Point-and-Click):**
   Opened via `[ + Ábra készítése ]`, presenting clean Hungarian form inputs with live instant SVG preview. Output SVGs **MUST** be pure, high-contrast black-and-white print-safe vector graphics (explicit strokes, readable math labels, zero dark-mode transparency bugs when printed):
   - **A. Koordináta-rendszer és Függvényábrázolás:**
     - Add 1–3 functions (e.g., `$f(x) = 2x - 3$`, `$g(x) = x^2 - 4$`, `$\sqrt{x}$`, `$|x - 1|$`, `$\sin(x)$`, `$\frac{1}{x}$`), configurable `$x_{\min}..x_{\max}$` and `$y_{\min}..y_{\max}$`, optional gridlines, labeled integer ticks, optional marked key points (roots, vertex, intersection dots).
   - **B. Háromszögek és Euklideszi Geometria:**
     - Templates: `Derékszögű`, `Általános`, `Egyenlő szárú`, `Egyenlő oldalú`.
     - Customizable vertex labels (`$A, B, C$`), side labels (`$a, b, c$`), angle arcs & labels (`$\alpha, \beta, \gamma$`).
     - Toggles: dashed altitude (`$m_a$` / `$m_c$`) with right-angle dot, right-angle dot symbol (Hungarian convention: quarter-arc with central dot!), circumscribed/inscribed circle, median/bisector.
   - **C. Négyszögek és Térbeli Testek:**
     - 2D shapes: `Paralelogramma`, `Trapéz`, `Rombusz`, `Deltoid`, `Téglalap`.
     - 3D solids: `Kocka`, `Téglatest`, `Henger`, `Gúla` (négyzet alapú), `Kúp`, `Gömb`.
     - Dimension labels (`$a, b, c, m, r, s$`), with occluded/internal edges automatically rendered as crisp dashed lines.
   - **D. Halmazábrák (Venn-diagramok):**
     - Toggle `2 halmazos (A, B)` vs. `3 halmazos (A, B, C)` inside optional universal set `$H$`.
     - **Interactive Click-to-Shade:** Teacher clicks directly on any elementary region in the preview to toggle print-friendly diagonal crosshatching (supporting any operation such as `$A \cap B$`, `$A \setminus B$`, `$\overline{A \cup B}$`).
   - **E. Számegyenes és Intervallumok:**
     - Specify 1 or 2 intervals (e.g., `$x \ge -2$` and `$x < 5$`) with explicit endpoint selectors: closed dot (`[x] Zárt / teli karika` for `$\le, \ge$`) vs. open circle (`[ ] Nyílt / üres karika` for `$<, >$`), shaded interval bar/hatching, and labeled tick values.

*Parametric Re-Editability:* Store the parametric JSON descriptor alongside the rendered SVG so clicking an existing diagram reopens its form with all previous parameters intact.

### 5.5 Core Import Workflows (Problem Packs & Legacy Teacher `.docx`)

Accessible from `[ Importálás ]` in the Left Pane:

1. **Bulk Problem Pack Importer (`*.hahnpack.zip` / `manifest.json` + `problems.jsonl` + `assets/`):**
   - Built as a first-class core feature (Section 8 defines the exact format) so when the teacher runs the **separate textbook PDF seeding workstream** later, importing 1,000+ problems from specific Hungarian books takes one click with progress reporting, Hungarian notation validation, source-registry auto-creation, and hash-based deduplication.
2. **Legacy Teacher Word (`.docx`) Worksheet Importer:**
   - Parses the teacher's existing short Word exam/practice files locally (converting native OMML equations to normalized LaTeX, preserving embedded figures), splits numbered lists (`1.`, `1/a`, `1.)`, `2. feladat`), lets the teacher pick a Source (e.g., *"Saját régi dolgozatok"*), and stages them for quick approval into the bank.
3. **Desktop Photo Drop:**
   - Dragging a `.jpg` / `.png` photo directly onto the Inbox drawer routes it through the exact same preprocessing + Vision OCR pipeline as Telegram captures.

### 5.6 Dual-Tier AI Orchestrator & Didactic Verification Engine

Implement a clean, provider-agnostic **AI Router** configured in Settings (supporting OpenAI-compatible, Anthropic, and Google Gemini REST endpoints, secure local API key storage, and per-tier model overrides):

| Tier                             | Workload                                                     | Reference Late-2026 Models (Configurable)                    | Priorities                                                 |
| -------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ | ---------------------------------------------------------- |
| **Tier 1 (Fast & Low-Cost)**     | Telegram handwriting Vision OCR, metadata auto-tagging, diagram bounding-box detection | Primary: `deepseek-flash` (`DeepSeek-V4.1-Flash`), Backup: `gemini-3.5-flash-lite` | Low cost, native multimodal Vision, structured JSON output |
| **Tier 2 (Deep Math Reasoning)** | "B Csoport" parallel mutation, "Modellmegoldás" step-by-step derivations, difficulty parity audit | Primary: `deepseek-v4-pro` (Reasoning), Alternatives: `claude-sonnet-5-5` / `gemini-3.8-flash` | Strong symbolic math rigor, natural Hungarian pedagogy     |

#### Pipeline A: "B Csoport" Mutation & Deterministic Mathematical Verification

Generating a parallel test variant **MUST NOT** be a naive random number swap. Execute a 4-stage pipeline per problem:

1. **Structural Didactic Analysis (Tier 2):** Extract the core pedagogical skill, equation family, root/solution type (e.g., integer roots, clean rational answer, exact special angle), and geometric constraints.
2. **Parameter Mutation (Tier 2):** Generate fresh parameters preserving structural equivalence and identical difficulty tier (also mutating parametric SVG diagram values cleanly when a parametric diagram is attached!).
3. **Deterministic Mathematical Sanity Gate (Local Code / CAS — NOT LLM self-trust alone!):**
   - *Quadratic equations:* If Group A has a perfect-square discriminant ($D \ge 0$, clean integer/simple rational roots), verify Group B satisfies the same property.
   - *Fractional / rational / logarithmic equations:* Verify denominators never vanish and log/sqrt arguments remain valid at the solution(s).
   - *Word problems:* Verify discrete quantities (people, objects, coins, ages) resolve to positive integers.
   - *Euclidean Geometry:* Verify strict triangle inequality ($a + b > c$), interior angles summing strictly to $180^\circ$, positive areas/volumes, and valid trigonometric domains ($|\sin \alpha| \le 1$).
   - *Notation Check:* Run the Hungarian Math Normalizer & Linter (Section 3.1).
4. **Bounded Retry & Transparency:** On failure, feed the exact deterministic failure reason back to Tier 2 (max 3 attempts). If still unresolved, insert the best draft with a clear amber badge (*"Kézi ellenőrzés javasolt"*) explaining why—never silently ship mathematically broken exam questions.
5. **Difficulty Equalizer Check:** After generating the full B Csoport sheet, compare total difficulty distribution against A Csoport and display a concise parity badge (*"A és B csoport nehézsége kiegyensúlyozott"*).

#### Pipeline B: "Modellmegoldás" (Master Solution Key)

Produces a textbook-quality Hungarian derivation for each problem on the active sheet (both A and B groups supported):

1. *Értelmezési tartomány meghatározása* (Domain / conditions, where applicable).
2. *Alkalmazott tételek, összefüggések* (Governing formulas and identities).
3. *Részletes számítási lépések* (Clear intermediate steps in strict Hungarian notation).
4. *Ellenőrzés és szöveges válasz* (Verification and clear boxed/highlighted final answer).

- Rendered cleanly in the `[ Modellmegoldás ]` tab and exportable/printable as a standalone A4 reference sheet.

### 5.7 Document Export, Typesetting & Safety-Valve Engine

Every assembled sheet supports two primary outputs plus one classroom projection output:

1. **Instant A4 PDF & Direct Print (Typst CLI — Bundled Locally):**
   - Sub-100ms local compilation (bundle the Windows `typst` binary inside the Tauri resource bundle so zero external installs are needed).
   - **Layout Standards:** A4 (`210mm x 297mm`), 20 mm margins, clean print-optimized serif/sans math typography, crisp embedded SVGs, non-breaking problem blocks (preventing a question header from stranding at the bottom of page 1 while its figure jumps to page 2).
   - **Teacher Layout Toggles:**
     - `[x] Pontozott kidolgozási sorok` (optional dotted scratchwork space beneath each problem).
     - `[ ] Kéthasábos takarékos elrendezés` (compact two-column A4 layout for short warm-ups / *beugrók* to save photocopy paper).
   - **Direct Print:** `[ Nyomtatás ]` / `Ctrl+P` compiles and triggers the native Windows print dialog (or built-in PDF viewer print flow).

2. **Lossless Editable Microsoft Word Export (`.docx` via Pandoc + OMML):**
   - Bundle Pandoc (or implement a verified native OOXML/OMML generator if cleaner—document in ADR) so zero external installs are required.
   - **Critical Fidelity Contract:**
     - Every math expression compiles into native **Office Math Markup Language (OMML `<m:oMath>`)** editable directly in Microsoft Word's built-in Equation Editor.
     - Headers render as clean Word tables with crisp bottom borders.
     - Parametric SVGs rasterize at high print DPI (300+ DPI PNG or native SVG+PNG fallback per OOXML standard) so Word 2016–2026 displays sharp figures reliably.

3. **Smartboard Projection Mode (`[ Táblai vetítés ]`):**
   - Fullscreen, high-contrast classroom presentation overlay displaying one problem (or its model solution) at a time in extra-large readable typography with simple `[ Előző ]` / `[ Következő ]` / `[ Megoldás mutatása ]` controls.

---

## 6. Software Part 2: Hahn-Matek Telegram Capture Bridge

### 6.1 Architectural Purpose

Enable the teacher to photograph a handwritten math problem, textbook page, or sketched geometry figure from anywhere (at home or at school) using his **OnePlus 7 Pro** via Telegram, and see it transcribed, cleaned, cropped, tagged, and ready in Desktop Studio seconds later—with **zero** native Android app maintenance, zero cloud hosting costs, and zero Windows LAN firewall headaches.

### 6.2 Telegram Bot Bridge Specification

- **Setup UX (Guided 3-Step Hungarian Wizard in Desktop Settings):**
  1. Paste Bot Token from `@BotFather` (saved securely in local config).
  2. Click `[ Csatlakozás tesztelése ]` -> shows a one-time 6-digit Hungarian pairing code (e.g., `/parositas 482917`) to send from the teacher's Telegram account to his private bot.
  3. Desktop receives the pairing command, permanently binds and displays the teacher's verified numeric `telegram_user_id`, and replies inside Telegram: *"Sikeresen összekapcsolva a Hahn-Matek asztali programmal!"*
- **Strict Security Whitelist:** Once paired, any message from a `user_id` other than the bound `telegram_user_id` is silently ignored.
- **Zero-Server Long-Polling Worker:**
  - Runs as a lightweight background async task inside Part 1's Rust backend whenever the desktop app is open and online.
  - Persists `last_update_id` in SQLite so photos taken at school during the day are automatically downloaded and processed the moment the teacher opens his laptop at home.
  - **Supported Telegram Inputs:**
    - Single photo (selects highest-resolution `PhotoSize` or uncompressed document image).
    - Multi-photo burst / Telegram album (`media_group_id` grouped cleanly into a single batch).
    - Optional caption text treated as `teacher_hint` (e.g., *"11. évf trigonometria, Sokszínű 11. 84/3"* -> passed to Tier 1 metadata tagger!).
  - **Confirmation Reply:** Bot replies concisely in Hungarian once downloaded/processed (e.g., *"Megérkezett és feldolgozva (1 fotó). Megtalálod a Beérkezett fotók között!"* or *"3 fotó megérkezett a sorozatból..."*).

### 6.3 Image Preprocessing & Desktop Inbox Review

1. **Automatic Handwriting Contrast & Shadow Cleanup:** Before sending to Vision OCR (and before saving cropped handwritten diagrams), apply a deterministic local image filter (EXIF orientation fix, background paper whitening / shadow removal, crisp contrast boost) while preserving the raw image as fallback.
2. **Vision OCR & Diagram Cropping:** Send enhanced image (+ optional `teacher_hint` caption) to Tier 1 Vision model with strict structured JSON output requesting:
   - Full Hungarian problem statement with normalized math expressions.
   - Bounding box coordinates `[x1, y1, x2, y2]` of any hand-drawn diagram(s) so Part 1 automatically crops and attaches them cleanly.
   - Suggested NAT 2020 metadata (`evfolyam`, `temakor_fo`, `nehezseg`, plus optional book `source_ref` if mentioned in the caption).
3. **Desktop Inbox Drawer (`[ Beérkezett fotók ]`):**
   - Side-by-side verification view: **Left:** Original photo (with zoom & optional manual crop adjustment for diagrams) | **Right:** Live editable visual problem card (using the exact same Visual Math Editor!) + cropped diagram + editable metadata & Book Source selector.
   - Actions: `[ Mentés a Feladatbankba ]`, `[ Mentés és átmásolás a lapra >> ]`, or `[ Elvetés ]`.

*(Deferred Backlog Note: A Local LAN Web PWA capture mode can optionally be added in a future release if the teacher ever wants fully offline-Wi-Fi mobile transfer; it is intentionally excluded from the core build to keep Part 2 simple and rock-solid.)*

---

## 7. UI/UX Aesthetic Direction, Layout & Opus 5.5 Visual Exclusions

### 7.1 Design Philosophy: "Academic Atelier / Crisp Paper & Ink"

Design Part 1 to feel like a calm, tactile, precision-crafted native desktop studio built for long evening exam-prep sessions on an ultrawide Windows laptop:

- **Spatial Ergonomics (Ultrawide-First):**
  - Clean, slim top window bar (App title, active worksheet name, quick actions: `Korábbi dolgozatok`, `Beérkezett fotók`, `Telegram kapcsolat`, `Beállítások`).
  - Resizable 50/50 Total Commander dual-pane body (`Feladatbank` left | `Szerkesztő` right) with generous breathing room, crisp 1px structural dividers, and clear visual distinction between the **Archive surface** (cool light neutral slate/paper) and the **Active A4 Paper surface** (pure crisp white sheet elevation).
- **Legibility for Veteran Eyes:**
  - Base UI text size `15px–16px`, math display text `17px–18px`, high WCAG AAA/AA contrast (`#111827` deep ink on `#FFFFFF` / `#F5F7FA`).
  - **Zero mystery icons:** Every interactive button displays a clear Lucide icon **paired with a concise Hungarian text label**.
  - Distinct semantic hierarchy: one unmistakable primary action color (deep academic slate-blue or forest-ink accent) for core verbs (`+ ÁTMÁSOLÁS A LAPRA >>`, `Nyomtatás / PDF`), muted secondary controls for edits, restrained amber for verification warnings, and soft red strictly for destructive actions with confirmation.

### 7.2 Explicit Visual Anti-Patterns (Opus 5.5 Frontend Exclusion List)

When designing and building the UI, **STRICTLY EXCLUDE** all of the following patterns:

- **NO** trendy generic AI cream/warm-beige/parchment wash backgrounds (`#FAF8F5`, `#F7F3EB`) or soft sepia "notebook" gimmicks.
- **NO** purple, indigo, or neon SaaS gradients, glassmorphic blur overlays, or glowing drop shadows.
- **NO** pill-shaped buttons everywhere (`rounded-full` overuse); use crisp, calm desktop button geometry (`4px–6px` border radius) with clear tactile borders and hover states.
- **NO** icon-only mystery toolbars lacking Hungarian labels or clear visual grouping.
- **NO** marketing hero banners, dashboard KPI stat widgets, sparklines, or multi-step SaaS onboarding carousels.
- **NO** cramped nested cards-inside-cards with excessive padding waste; keep problem cards scannable so 3–4 problems fit comfortably in the Left Pane at once.
- **NO** raw technical terminology (`LaTeX`, `JSON`, `SQLite`, `FTS5`, `OMML`, `Typst`, `HTTP 500`, `API token` outside the dedicated Settings wizard) exposed in teacher-facing controls or error banners.

---

## 8. Separate Post-Core Workstream: Hungarian Textbook PDF Seeding Contract

> **Scope Rule:** Do **NOT** build the multi-hundred-page PDF OCR/extraction pipeline during Phases 0–4. Build **only** the **Problem Pack Import Contract** inside Part 1 so that after the entire application is working and verified, a dedicated standalone seeding session can process large Hungarian textbook PDFs (e.g., *Sokszínű Matematika 9–12.*, *Hajnal Imre*, *Feladatgyűjtemények*) into `.hahnpack.zip` archives and load them cleanly in seconds.

### 8.1 Versioned Problem Pack Format (`*.hahnpack.zip`, Schema v1)

Inside any `.hahnpack.zip` archive:

- `manifest.json`:

  ~~~~json
  {
    "schema_version": 1,
    "pack_id": "sokszinu-mat-10-2026",
    "created_at": "2026-12-05T10:00:00Z",
    "source": {
      "id": "sokszinu-mat-10",
      "title": "Sokszínű Matematika 10.",
      "short_label": "Sokszínű 10.",
      "category": "tankonyv",
      "authors": "Ábrahám Gábor és szerzőtársai (Mozaik Kiadó)",
      "grade_hint": 10,
      "edition_year": "2024",
      "isbn": "optional"
    },
    "problem_count": 640
  }
  ~~~~

- `problems.jsonl` (one validated problem JSON object per line):

  - Fields: `external_id`, `evfolyam`, `szint`, `temakor_fo`, `temakor_al`, `nehezseg`, `tipus`, `source_ref` (e.g. `"145/8"`), `chapter_hint`, `ajanlott_pontszam`, `cimkek`, `statement_markdown_math` (or canonical structured doc), `solution_markdown_math` (optional), `assets` (relative paths into `assets/` inside the zip).

- `assets/`: Cropped textbook diagrams (`.png` / `.svg`).

### 8.2 Part 1 Importer Guarantees (Built in Core Phase 3)

- `[ Importálás -> Feladatcsomag betöltése (.hahnpack.zip) ]` in the Left Pane (plus an equivalent headless CLI subcommand for fast bulk loading during the future seeding session).
- Runs every imported problem through the **Hungarian Math Normalizer** (`INV-02`), creates or updates the `sources` registry record, copies diagram assets into `%APPDATA%/HahnMatek/assets/`, deduplicates via `content_hash` / `external_id` (skipping exact duplicates cleanly on re-import), wraps the batch in a single fast SQLite transaction, rebuilds/updates FTS5, and displays a clean Hungarian import summary (*"632 új feladat betöltve (8 már szerepelt a bankban)"*).

---

## 9. Phased Implementation Plan & Subagent Parallelization Map

Execute this project in clean, verifiable phases—leveraging subagents in parallel where modules have crisp interface boundaries:

- **Phase 0 — Architecture Discovery, ADRs & Harness Setup:**
  - Verify latest 2026 dependencies (Tauri v2, Typst binary bundling, Pandoc/OMML strategy, MathLive+Tiptap compatibility, CAS/verification engine choice, Rust Telegram long-polling & image preprocessing crates, pure-Rust `.docx` import).
  - Write concise ADRs in `docs/adr/`.
  - Scaffold monorepo/workspace (`apps/desktop/`, `packages/math-core/`, or equivalent clean Rust+TS structure), lean `CLAUDE.md`, `.claude/rules/`, and test harness.
- **Phase 1 — Core Desktop Vertical Slice (Offline-First MVP):**
  - SQLite schema (`sources`, `problems`, `worksheets`, `inbox_jobs`) + Hungarian accent-folding FTS5 + 30-problem authentic Hungarian NAT 2020 seed bank + virtualized Problem Bank list.
  - Hungarian Math Normalizer & Linter (`math-core`) with comprehensive unit tests.
  - Dual-pane UI (`Feladatbank` with Book Source filter + `Szerkesztő`), Total Commander transfer, auto-numbering, MS Word-style MathLive visual toolbar.
  - Bundled Typst A4 PDF compiler + Lossless Pandoc/OMML `.docx` exporter + export verification tests.
- **Phase 2 — Diagram Studio & AI Intelligence:**
  - All 5 Parametric SVG Diagram Studio builders (Coordinate/Functions, Euclidean Triangles, Quadrilaterals & 3D Solids, Click-to-Shade Venn Diagrams, Number Line Intervals) with print-safe SVG output.
  - Provider-agnostic Dual-Tier AI Router + Settings UI (secure key storage, Book Source management, offline graceful degradation).
  - "B Csoport" 4-stage pipeline with **deterministic mathematical sanity verification** + retry loop + Difficulty Parity badge.
  - "Modellmegoldás" step-by-step generator + `[ Modellmegoldás ]` tab.
- **Phase 3 — Software Part 2 (Telegram Capture Bridge) & Core Importers:**
  - Private Telegram Bot long-polling adapter with guided 3-step pairing wizard, `telegram_user_id` strict whitelist, single photo & album (`media_group_id`) support, caption hints, and confirmation replies.
  - Local image contrast/shadow enhancer + Vision OCR + diagram bounding-box cropper + Desktop Side-by-Side Inbox Review Drawer + native Windows Toast notification + desktop photo drag-and-drop.
  - Versioned **Bulk Problem Pack Importer (`*.hahnpack.zip`)** (UI + CLI hook ready for future textbook seeding) and lightweight **Legacy Teacher `.docx` Worksheet Importer**.
- **Phase 4 — Ultrawide Polish & Idea Backlog Integration:**
  - Side-by-side A/B split comparison toggle on ultrawide monitors.
  - Live point counter + customizable Hungarian 1–5 grading scale calculator (`Ponthatárok`).
  - Compact two-column A4 warm-up export mode + optional dotted answer lines toggle.
  - Custom user tags, workspace backup/restore `.zip`, and high-contrast Smartboard Projection Mode.
- ***(Separate Future Session — Post-Core)* Phase 5 — Multi-Hundred-Page Hungarian Textbook PDF Seeding:**
  - Dedicated offline/batch pipeline ingesting user-supplied Hungarian textbook PDFs into validated `*.hahnpack.zip` packs loaded via Phase 3's importer.

---

## 10. Deterministic Verification Harness & Definition of Done

No phase is complete based on model self-assertion alone. Build and run these **automated checks** continuously (enforced via tests and Claude Code Stop hooks):

### 10.1 Unit & Domain Logic Gates

1. **Hungarian Notation Suite:** Automated tests asserting `3.5 -> 3{,}5`, `\tan(x) -> \operatorname{tg}(x)`, `\cot(x) -> \operatorname{ctg}(x)`, scalar `*` / `\times -> \cdot`, coordinate `(2.5, -1) -> (2{,}5; -1)`, interval `[1, 4] -> [1; 4]`, and vector arrow preservation.
2. **Accent-Insensitive FTS5 & Source Filter Suite:** Automated SQLite test verifying Hungarian queries without diacritics (`masodfoku`, `szogfuggveny`, `terfogat`) accurately retrieve accented records and combine cleanly with `source_id` (book) filters.
3. **B-Csoport Mathematical Sanity Suite:** Deterministic tests proving the verifier **rejects** invalid mutations (e.g., triangle `$a=2, b=3, c=9$`, zero denominator `$x=2$` in `$\frac{1}{x-2}$`, non-integer root when integer root invariant is active, negative person count in word problems) and **accepts** valid parallel variants.
4. **Parametric SVG Snapshot Suite:** Tests generating all 5 diagram categories and validating well-formed XML/SVG, bounded viewBox, explicit stroke widths, and zero unescaped entities.

### 10.2 End-to-End Export & Integration Gates

5. **Typst PDF Compilation Gate:** Automated fixture test compiling a complete Hungarian multi-problem exam (containing fractions, roots, Greek letters, Hungarian headers, and an embedded parametric SVG triangle) via bundled Typst CLI -> asserting exit code `0`, valid PDF header, and non-zero page count.
6. **Lossless `.docx` OMML Inspection Gate:** Automated fixture test exporting the same exam to `.docx`, unzipping `word/document.xml`, and programmatically asserting:
   - Presence of valid Office Math `<m:oMath>` nodes (confirming real editable Word equations, NOT images or broken text).
   - Presence of embedded diagram image relationships and Hungarian header table cells.
7. **Part 2 -> Part 1 Telegram Bridge Integration Gate:** Automated integration test feeding mocked Telegram `getUpdates` JSON payloads (single photo, multi-photo album with `media_group_id`, caption hint, and an unauthorized stranger `user_id` that **MUST** be dropped) -> verifying strict whitelist enforcement, idempotency, image contrast enhancement artifact creation, mocked Vision OCR parsing, bounding-box crop output, and persistence in the SQLite Inbox table.
8. **Problem Pack (`*.hahnpack.zip`) Round-Trip Gate:** Automated fixture test importing a sample `.hahnpack.zip` archive containing a Hungarian textbook source, 10 problems, and diagram assets -> asserting `sources` creation, Hungarian notation normalization, FTS5 searchability, asset copying, and zero duplicate insertions when imported a second time.

### 10.3 Build, Visual & Spec-Compliance Gates

9. **Zero-Error Compilation:** `cargo test` + `cargo clippy` (Rust/Tauri backend), frontend `typecheck` + `lint` + unit tests, and production bundle verification.
10. **Fresh-Context Visual & Spec Review:** Capture desktop UI screenshots (dual-pane default, visual math toolbar open, SVG Diagram Studio, Telegram Inbox review drawer, Book Source filter/management) and run an independent Reviewer subagent auditing strictly against `SPEC.md`—specifically verifying:
    - Zero raw LaTeX visible in standard teacher workflows (`INV-01`).
    - Zero Visual Anti-Patterns from Section 7.2.
    - 100% idiomatic Hungarian UI labels (`INV-09`).


---

## Addendum A: Érettségi Archive First-Class Support (Phase 1 Schema & UI)

### A.1 Schema & Problem Pack Extensions
Extend the `sources` and `problems` tables (and `docs/schemas/hahnpack-v1.schema.json` with optional fields so existing packs remain valid):

- **`sources` table additions:**
  - `kind`: `TEXT NOT NULL DEFAULT 'own'` — enum: `'textbook' | 'erettsegi' | 'own' | 'worksheet'`.
  - `exam_year`: `INTEGER NULL` (e.g., `2011`, `2024`).
  - `exam_session`: `TEXT NULL` — enum: `'majus' | 'oktober' | 'februar'`.
  - `exam_level`: `TEXT NULL` — enum: `'kozep' | 'emelt'`.
- **`problems` table additions:**
  - `exam_part`: `TEXT NULL` (e.g., `'I.'`, `'II/A.'`, `'II/B.'`, `'II.'`).
  - `exam_number`: `INTEGER NULL` (official problem index within the exam paper, e.g., `1..18`, used for canonical exam-paper ordering).
  - `official_points`: `INTEGER NULL` (official maximum points from the Oktatási Hivatal scoring guide).
- **Index:** Composite index on `(source_id, exam_number)` and on `sources(kind, exam_year, exam_session, exam_level)` for instant filtering across 20+ years of exams.

### A.2 Problem Bank Visual Separation & Filtering (Left Pane)
- **Top-Level Scope Switcher:** Place a clear 3-way segmented control at the top of the Left Pane:
  - `[ Minden feladat ]` | `[ Tankönyvek & Saját ]` | `[ Érettségi ]`
- **Visual Distinction on Problem Cards:**
  - Every problem whose source has `kind = 'erettsegi'` MUST be visually unmistakable from textbook/own problems even when viewing `[ Minden feladat ]`:
    - Distinct left accent stripe + compact high-contrast metadata badge using existing ADR-013 design tokens (e.g., `ÉRETTSÉGI • 2011. május • Közép • II/13 • 12 p`).
    - Non-érettségi cards retain the standard neutral border and muted source label (e.g., `Sokszínű Mat. 10. • 145/8`).
- **Érettségi Filter Bar:** When `[ Érettségi ]` is active:
  - Expose dedicated filter dropdowns/chips for **Év** (e.g., `Minden év`, `2026`, …, `2011`, …), **Időszak** (`Május` / `Október`), **Szint** (`Középszint` / `Emelt`), and **Rész** (`I.`, `II/A.`, `II/B.`), composable with **Témakör** and **FTS5 keyword search**.
  - When a single specific Érettségi paper is selected (e.g., `2011. május – Középszint`), sort results strictly by `exam_number ASC` and render lightweight section dividers (`I. rész`, `II/A. rész`, `II/B. rész`) so the teacher can browse the full exam paper and drag-and-drop or click `+ Átmásolás` on any exercise.
- **Phase 1 Seed Bank Requirement:** Include at least 6–8 realistic Hungarian Érettségi problems across at least two distinct years/sessions (e.g., `2011. május` and `2024. május`) inside the 30-problem Phase 1 seed bank so Érettségi filtering, visual differentiation, and canonical `exam_number` ordering are verified in Phase 1.

---

## Addendum B: Per-Problem Variant Generator ("Másik változat", Phase 3)

### B.1 Shared Single-Problem Mutation Engine
- Build the Phase 3 mutation pipeline around a single composable core function in `crates/ai`:
  `mutate_single_problem(problem, mode: MutationMode)` where `MutationMode` is:
  - `NumbersOnly` (*„Számok cseréje”*): Preserves wording, structure, and didactic objective while substituting new parameters and running the deterministic local math verifier (ADR-007).
  - `StoryAndNumbers` (*„Új szöveges keret”*): Intended for word problems (*szöveges feladatok*); rewrites the real-world scenario/story and names into a fresh everyday Hungarian context AND refreshes the numbers while preserving the exact underlying mathematical model, difficulty, and clean solvability.
- Whole-sheet `B Csoport` generation simply invokes `mutate_single_problem(..., NumbersOnly)` across all problems on the active sheet.

### B.2 Right Pane Card UX
- Every problem card on the active sheet exposes a clear action button **`[ ↻ Másik változat ]`** (always visible in the card toolbar, visually emphasized on hover — never hidden behind hover-only discovery).
- Clicking it opens a compact two-option choice:
  - `Számok cseréje (azonos szöveg)`
  - `Új szöveges keret és számok`
- **Non-Destructive Replacement (ADR-005 sheet isolation):**
  - Replaces only the sheet's local copy of the problem (never mutating the original bank record).
  - Immediately surfaces a compact inline banner on the card with **`[ ↶ Vissza az eredetire ]`**, **`[ ↻ Még egyet ]`**, and **`[ + Mentés a bankba ]`** (saves the new variant as a separate `own` problem in SQLite if the teacher wants to keep it).
  - If the problem includes a parametric SVG diagram whose parameters changed, update the diagram parameters in lockstep; if it has a static raster image, warn clearly (*„Az ábra nem frissült automatikusan — ellenőrizze a számokat!”*).

---

## Addendum C: Phase 4 — AI Feladatsor Összeállító (Natural-Language Worksheet Composer)

### C.1 Purpose & Core Invariant
Enable the teacher to describe a desired lesson sheet or test in plain Hungarian (e.g., *"Csinálj egy feladatsort a holnapi órámra a 9-edikes diákoknak trigonometria bevezetésre"* or *"Készíts 45 perces középszintű érettségi gyakorlót valószínűségszámításból"*) and receive a ready-to-edit worksheet populated **exclusively from real problems in the local SQLite bank**.

- **Hard Invariant (`INV-AI-NO-FABRICATION`):** The composer MUST NEVER invent problem statements or formulas. Its final structured output may only reference existing `problem.id` values returned by the local `search_bank` tool in the same session, and Rust rejects any unknown ID.

### C.2 Architecture (Native Function Calling — No MCP)
- Implemented in `crates/ai/src/composer.rs` and exposed via a single Tauri command bridging `store` and `ai`. No MCP server, no new crates, no extra database tables.
- **Model Tier:** Uses Tier 1 (`gemini-4-hydrogen` with `thinking_level: "MEDIUM"` or `"LOW"`, fallback `deepseek-flash`).
- **Execution Loop (max 3 tool rounds):**
  1. Model receives the Hungarian request, the official NAT 2020 branch list, and one read-only tool:
     `search_bank({ evfolyam?, szint?, temakor_fo?, nehezseg_max?, tipus?, source_kind?, exam_year_min?, exam_year_max?, exam_part?, keywords?, limit })`.
  2. Rust executes the local SQLite/FTS5 query and returns up to 35 compact candidate summaries (ID, metadata, source/érettségi tag, points, truncated statement).
  3. If results are sparse (e.g., grade 9 has no trigonometry exercises because they are tagged grade 10), the model may relax one filter on round 2 and retry.
  4. Final structured JSON output returns:
     - `suggested_title`: Hungarian title
     - `document_type`: `'gyakorlo' | 'temazaro'`
     - `selected_ids`: ordered list of existing `problem.id`s (easiest → hardest)
     - `backup_pool_ids`: remaining relevant candidate IDs for zero-API swapping
     - `note_hu`: 1–2 sentence Hungarian summary explaining the selection and any relaxed filter (e.g., *"9. évfolyamos trigonometria nincs a bankban, ezért 10. évfolyamos alapfeladatokból (★) válogattam."*)

### C.3 UI & Ergonomics (Zero Chat Clutter)
- No chat sidebar and no floating chatbot widget.
- A single prominent button **`[ ✨ Összeállítás kérés alapján ]`** in the Right Pane toolbar and empty state opens a focused modal containing:
  - One large Hungarian text box with rotating example placeholders.
  - 4 one-click preset chips that pre-fill/assist the request: `Beugró (3 db)`, `Órai gyakorló (6–8 db)`, `Témazáró (45 perc)`, `Érettségi gyakorló (I. rész)`.
  - One primary button: **`[ Feladatsor összeállítása ]`**.
- **Zero-API Instant Swap:** While the generated sheet is open, each auto-picked card offers a **`[ ⇄ Másik hasonlót ]`** action that swaps in the next unused problem from `backup_pool_ids` locally in <5 ms without calling any AI API.
- **Verification Gate (Phase 4):** Integration test with a mocked tool-calling LLM response proving: (a) fabricated IDs are rejected, (b) filter relaxation works when grade 9 returns 0 hits, (c) `source_kind = 'erettsegi'` filters strictly to past exams, and (d) `[ ⇄ Másik hasonlót ]` swaps without issuing a network request.
