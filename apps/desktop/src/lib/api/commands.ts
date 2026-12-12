/**
 * Typed wrappers for every IPC command (table in `crates/app/src/lib.rs`, ADR-015).
 * Types come from `../bindings` (generated from Rust by ts-rs — never edit those by hand).
 */
import type { AiCallRecord } from "../bindings/AiCallRecord";
import type { AiSettings } from "../bindings/AiSettings";
import type { AiSettingsView } from "../bindings/AiSettingsView";
import type { AppStatus } from "../bindings/AppStatus";
import type { ComposeRequest } from "../bindings/ComposeRequest";
import type { ComposeResult } from "../bindings/ComposeResult";
import type { ConnectionResult } from "../bindings/ConnectionResult";
import type { DegreeSequenceResult } from "../bindings/DegreeSequenceResult";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import type { GeometryFrame } from "../bindings/GeometryFrame";
import type { GeometrySpec } from "../bindings/GeometrySpec";
import type { ExportRequest } from "../bindings/ExportRequest";
import type { ExamDraft } from "../bindings/ExamDraft";
import type { ExamImportProgress } from "../bindings/ExamImportProgress";
import type { ExportResult } from "../bindings/ExportResult";
import type { DuplicateMatch } from "../bindings/DuplicateMatch";
import type { DuplicatePair } from "../bindings/DuplicatePair";
import type { DuplicatePolicy } from "../bindings/DuplicatePolicy";
import type { Facets } from "../bindings/Facets";
import type { GroupBResult } from "../bindings/GroupBResult";
import type { ImportProgress } from "../bindings/ImportProgress";
import type { ImportSummary } from "../bindings/ImportSummary";
import type { InboxCommitResult } from "../bindings/InboxCommitResult";
import type { InboxJob } from "../bindings/InboxJob";
import type { InboxReadyEvent } from "../bindings/InboxReadyEvent";
import type { MergedVariant } from "../bindings/MergedVariant";
import type { MergePreview } from "../bindings/MergePreview";
import type { MergeRequest } from "../bindings/MergeRequest";
import type { ModelSolutionResult } from "../bindings/ModelSolutionResult";
import type { PagePreview } from "../bindings/PagePreview";
import type { PackPreview } from "../bindings/PackPreview";
import type { PairingInfo } from "../bindings/PairingInfo";
import type { Normalized } from "../bindings/Normalized";
import type { NormalizedDoc } from "../bindings/NormalizedDoc";
import type { PrintPrefs } from "../bindings/PrintPrefs";
import type { Problem } from "../bindings/Problem";
import type { ProblemInput } from "../bindings/ProblemInput";
import type { Progress } from "../bindings/Progress";
import type { ProviderKind } from "../bindings/ProviderKind";
import type { RenderedDiagram } from "../bindings/RenderedDiagram";
import type { SaveProblemResult } from "../bindings/SaveProblemResult";
import type { SolutionLevel } from "../bindings/SolutionLevel";
import type { SwapResult } from "../bindings/SwapResult";
import type { SearchPage } from "../bindings/SearchPage";
import type { SearchQuery } from "../bindings/SearchQuery";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import type { SheetItem } from "../bindings/SheetItem";
import type { Source } from "../bindings/Source";
import type { TelegramStatus } from "../bindings/TelegramStatus";
import type { TemakorFo } from "../bindings/TemakorFo";
import type { Tier } from "../bindings/Tier";
import type { TopicChangeKind } from "../bindings/TopicChangeKind";
import type { TopicNode } from "../bindings/TopicNode";
import type { TopicPathPreview } from "../bindings/TopicPathPreview";
import type { TopicRef } from "../bindings/TopicRef";
import type { VariantMode } from "../bindings/VariantMode";
import type { VariantResult } from "../bindings/VariantResult";
import type { WordImportResult } from "../bindings/WordImportResult";
import type { VennRegion } from "../bindings/VennRegion";
import type { HitRegion } from "../bindings/HitRegion";
import type { Worksheet } from "../bindings/Worksheet";
import type { WorksheetSummary } from "../bindings/WorksheetSummary";
import { call, onEvent } from "./transport";

export const api = {
  appStatus: () => call<AppStatus>("app_status"),

  // Sources (Könyvek / források)
  listSources: () => call<Source[]>("list_sources"),
  saveSource: (source: Source) => call<Source>("save_source", { source }),
  deleteSource: (id: string) => call<null>("delete_source", { id }),

  // Feladatbank
  searchProblems: (query: SearchQuery) =>
    call<SearchPage>("search_problems", { query }),
  getProblem: (id: number) => call<Problem>("get_problem", { id }),
  saveProblem: (input: ProblemInput) =>
    call<SaveProblemResult>("save_problem", { input }),
  deleteProblem: (id: number) => call<null>("delete_problem", { id }),
  facets: () => call<Facets>("facets"),

  // Duplicates and merges (ADR-024 §3–5)
  findDuplicates: (input: ProblemInput) =>
    call<DuplicateMatch[]>("find_duplicates", { input }),
  problemDuplicates: (id: number) =>
    call<DuplicateMatch[]>("problem_duplicates", { id }),
  findAllDuplicates: () => call<DuplicatePair[]>("find_all_duplicates"),
  mergePreview: (a: number, b: number) =>
    call<MergePreview>("merge_preview", { a, b }),
  mergeProblems: (request: MergeRequest) =>
    call<Problem>("merge_problems", { request }),
  splitMerge: (id: number) => call<null>("split_merge", { id }),
  dismissDuplicate: (a: number, b: number) =>
    call<null>("dismiss_duplicate", { a, b }),
  mergedVariants: (id: number) =>
    call<MergedVariant[]>("merged_variants", { id }),

  // Témakörfa (ADR-025)
  /** The whole tree (flat); counts are of the bank problems matching `query` (its `topic_id` is ignored). */
  topicTree: (query?: SearchQuery) => call<TopicNode[]>("topic_tree", query ? { query } : {}),
  previewTopicPath: (temakorFo: TemakorFo, path: string[]) =>
    call<TopicPathPreview>("preview_topic_path", { temakor_fo: temakorFo, path }),
  createTopic: (parentId: number, name: string, gradeHint?: number) =>
    call<TopicNode>("create_topic", gradeHint != null ? { parent_id: parentId, name, grade_hint: gradeHint } : { parent_id: parentId, name }),
  renameTopic: (id: number, name: string) => call<TopicNode>("rename_topic", { id, name }),
  /** Also reorders: `index` is the position among the new siblings (end when omitted). */
  moveTopic: (id: number, parentId: number, index?: number) =>
    call<null>("move_topic", index != null ? { id, parent_id: parentId, index } : { id, parent_id: parentId }),
  mergeTopics: (from: number, into: number) => call<null>("merge_topics", { from, into }),
  deleteTopic: (id: number, moveProblemsTo?: number) =>
    call<null>("delete_topic", moveProblemsTo != null ? { id, move_problems_to: moveProblemsTo } : { id }),
  undoTopicChange: () => call<TopicChangeKind | null>("undo_topic_change"),
  canUndoTopicChange: () => call<boolean>("can_undo_topic_change"),
  setProblemTopics: (problemId: number, topicIds: number[]) =>
    call<TopicRef[]>("set_problem_topics", { problem_id: problemId, topic_ids: topicIds }),

  // Math (single normalizer in Rust — never normalize in the UI, INV-02)
  normalizeMath: (latex: string) =>
    call<Normalized>("normalize_math", { latex }),
  /** Canonical math → readable plain text the teacher can edit (`-1/2`, `√2`). */
  mathPlainText: (latex: string) => call<string>("math_plain_text", { latex }),
  /** Typed plain text (`1/2`, `π`) → canonical math. */
  mathFromPlain: (text: string) => call<string>("math_from_plain", { text }),
  normalizeDoc: (doc: JsonValue) =>
    call<NormalizedDoc>("normalize_doc", { doc }),

  // Worksheets
  listWorksheets: () => call<WorksheetSummary[]>("list_worksheets"),
  getWorksheet: (id: number) => call<Worksheet>("get_worksheet", { id }),
  latestDraft: () => call<Worksheet | null>("latest_draft"),
  saveWorksheet: (worksheet: Worksheet) =>
    call<Worksheet>("save_worksheet", { worksheet }),
  deleteWorksheet: (id: number) => call<null>("delete_worksheet", { id }),
  duplicateWorksheet: (id: number) =>
    call<Worksheet>("duplicate_worksheet", { id }),

  // Diagrams
  renderDiagram: (spec: DiagramSpec) =>
    call<RenderedDiagram>("render_diagram", { spec }),
  vennRegions: (spec: DiagramSpec) =>
    call<VennRegion[]>("venn_regions", { spec }),
  /** Click-to-edit regions of any diagram kind (generalizes `vennRegions`; ADR-021 §6). */
  diagramHitRegions: (spec: DiagramSpec) =>
    call<HitRegion[]>("diagram_hit_regions", { spec }),
  /** Scene → SVG transform of a geometry figure (for dragging points); `null` for other kinds (ADR-023). */
  geometryFrame: (spec: DiagramSpec) =>
    call<GeometryFrame | null>("geometry_frame", { spec }),
  /** "Szabad szerkesztésként folytatom": a triangle or plane quadrilateral as an editable geometry scene. */
  diagramToGeometry: (spec: DiagramSpec) =>
    call<GeometrySpec>("diagram_to_geometry", { spec }),
  defaultDiagram: (kind: DiagramSpec["kind"]) =>
    call<DiagramSpec>("default_diagram", { kind }),
  graphFromDegrees: (degrees: number[]) =>
    call<DegreeSequenceResult>("graph_from_degrees", { degrees }),
  assetDataUrl: (path: string) => call<string>("asset_data_url", { path }),
  uploadImage: (path: string, altHu?: string) =>
    call<import("../bindings/Figure").Figure>(
      "upload_image",
      altHu ? { path, alt_hu: altHu } : { path },
    ),
  /** „Átrajzolás szerkeszthető ábrává”: the AI redraws a picture of a task as an editable figure. */
  redrawImageFigure: (path: string) =>
    call<import("../bindings/FigureRedrawResult").FigureRedrawResult>("redraw_image_figure", { path }),
  /** „Ábra fotóról”: a placeholder starts waiting for the next photo sent to the Telegram bot. */
  figureListenStart: () => call<import("../bindings/FigureListen").FigureListen>("figure_listen_start"),
  figureListenStatus: (claimId: string) =>
    call<import("../bindings/FigureListenStatus").FigureListenStatus>("figure_listen_status", { claim_id: claimId }),
  figureListenCancel: (claimId: string) => call<null>("figure_listen_cancel", { claim_id: claimId }),
  /** A photo from this computer for the waiting placeholder (desktop: `path`; browser: the file's bytes). */
  figureListenPhoto: (claimId: string, photo: { path: string } | { fileName: string; bytesBase64: string }) =>
    call<import("../bindings/FigureListenStatus").FigureListenStatus>(
      "figure_listen_photo",
      "path" in photo
        ? { claim_id: claimId, path: photo.path }
        : { claim_id: claimId, file_name: photo.fileName, bytes_base64: photo.bytesBase64 },
    ),
  uploadImageBytes: (fileName: string, bytesBase64: string, altHu?: string) =>
    call<import("../bindings/Figure").Figure>(
      "upload_image_bytes",
      altHu
        ? { file_name: fileName, bytes_base64: bytesBase64, alt_hu: altHu }
        : { file_name: fileName, bytes_base64: bytesBase64 },
    ),

  // Export
  exportPdf: (request: ExportRequest) =>
    call<ExportResult>("export_pdf", { request }),
  exportDocx: (request: ExportRequest) =>
    call<ExportResult>("export_docx", { request }),
  /** A4 page images of an export (150 dpi for the preview, 300 dpi for printing). */
  renderPages: (request: ExportRequest, dpi?: number) =>
    call<PagePreview>("render_pages", dpi ? { request, dpi } : { request }),

  // Print preferences (Beállítások → Nyomtatás)
  getPrintPrefs: () => call<PrintPrefs>("get_print_prefs"),
  savePrintPrefs: (prefs: PrintPrefs) =>
    call<PrintPrefs>("save_print_prefs", { prefs }),

  // AI
  getAiSettings: () => call<AiSettingsView>("get_ai_settings"),
  saveAiSettings: (settings: AiSettings) =>
    call<AiSettingsView>("save_ai_settings", { settings }),
  setApiKey: (provider: ProviderKind, key: string | null, host?: string) =>
    call<AiSettingsView>(
      "set_api_key",
      host ? { provider, key, host } : { provider, key },
    ),
  testAiConnection: (tier: Tier) =>
    call<ConnectionResult>("test_ai_connection", { tier }),
  /** Developer debug view: the last 200 AI calls, oldest first (no keys, headers or images). */
  aiDebugLog: () => call<AiCallRecord[]>("ai_debug_log"),
  aiDebugClear: () => call<null>("ai_debug_clear"),
  generateGroupB: (items: SheetItem[]) =>
    call<GroupBResult>("generate_group_b", { items }),
  /** Generate a new version from the source version's items (same pipeline as `generateGroupB`). */
  generateGroup: (items: SheetItem[]) =>
    call<GroupBResult>("generate_group", { items }),
  /** `force`: replace an official solution (the teacher confirmed, ADR-020). */
  generateModelSolution: (item: SheetItem, level: SolutionLevel, force = false) =>
    call<ModelSolutionResult>(
      "generate_model_solution",
      force ? { item, level, force } : { item, level },
    ),
  onGroupBProgress: (cb: (p: Progress) => void) =>
    onEvent<Progress>("group_b_progress", cb),

  // Telegram capture bridge (Phase 3)
  telegramStatus: () => call<TelegramStatus>("telegram_status"),
  telegramSetToken: (token: string | null) =>
    call<TelegramStatus>("telegram_set_token", { token }),
  telegramStartPairing: () => call<PairingInfo>("telegram_start_pairing"),
  telegramUnpair: () => call<TelegramStatus>("telegram_unpair"),
  onTelegramStatus: (cb: (s: TelegramStatus) => void) =>
    onEvent<TelegramStatus>("telegram_status", cb),

  // Beérkezett fotók (Capture Inbox)
  listInbox: (includeDone = false) =>
    call<InboxJob[]>("list_inbox", { include_done: includeDone }),
  inboxDropPhoto: (fileName: string, bytesBase64: string) =>
    call<InboxJob>("inbox_drop_photo", {
      file_name: fileName,
      bytes_base64: bytesBase64,
    }),
  inboxRetry: (jobId: string) =>
    call<InboxJob>("inbox_retry", { job_id: jobId }),
  inboxCommit: (jobId: string, input: ProblemInput, saveToBank: boolean) =>
    call<InboxCommitResult>("inbox_commit", {
      job_id: jobId,
      input,
      save_to_bank: saveToBank,
    }),
  inboxDiscard: (jobId: string) =>
    call<null>("inbox_discard", { job_id: jobId }),
  onInboxChanged: (cb: () => void) =>
    onEvent<unknown>("inbox_changed", () => cb()),
  onInboxReady: (cb: (e: InboxReadyEvent) => void) =>
    onEvent<InboxReadyEvent>("inbox_ready", cb),

  // Importers
  importPack: (path: string, onDuplicate: DuplicatePolicy = "skip") =>
    call<ImportSummary>("import_pack", { path, on_duplicate: onDuplicate }),
  previewPack: (path: string) => call<PackPreview>("preview_pack", { path }),
  previewPackBytes: (fileName: string, bytesBase64: string) =>
    call<PackPreview>("preview_pack_bytes", {
      file_name: fileName,
      bytes_base64: bytesBase64,
    }),
  importPackBytes: (
    fileName: string,
    bytesBase64: string,
    onDuplicate: DuplicatePolicy = "skip",
  ) =>
    call<ImportSummary>("import_pack_bytes", {
      file_name: fileName,
      bytes_base64: bytesBase64,
      on_duplicate: onDuplicate,
    }),
  importWord: (path: string) => call<WordImportResult>("import_word", { path }),
  importWordBytes: (fileName: string, bytesBase64: string) =>
    call<WordImportResult>("import_word_bytes", {
      file_name: fileName,
      bytes_base64: bytesBase64,
    }),
  onImportProgress: (cb: (p: ImportProgress) => void) =>
    onEvent<ImportProgress>("import_progress", cb),

  // Érettségi PDF import with the official scoring guide (ADR-020)
  erettsegiAnalyze: (feladatlapBase64: string, utmutatoBase64: string | null) =>
    call<ExamDraft>("erettsegi_analyze", {
      feladatlap_base64: feladatlapBase64,
      utmutato_base64: utmutatoBase64,
    }),
  erettsegiSave: (draft: ExamDraft, onDuplicate: DuplicatePolicy = "skip") =>
    call<ImportSummary>("erettsegi_save", { draft, on_duplicate: onDuplicate }),
  onErettsegiProgress: (cb: (p: ExamImportProgress) => void) =>
    onEvent<ExamImportProgress>("erettsegi_progress", cb),
  sourceGradingNotes: (id: string) =>
    call<string | null>("source_grading_notes", { id }),

  // „Másik változat” (per-problem variants)
  mutateItem: (item: SheetItem, mode: VariantMode) =>
    call<VariantResult>("mutate_item", { item, mode }),
  saveItemToBank: (item: SheetItem, sourceId?: string | null) =>
    call<SaveProblemResult>(
      "save_item_to_bank",
      sourceId ? { item, source_id: sourceId } : { item },
    ),

  // AI Feladatsor Összeállító
  composeWorksheet: (request: ComposeRequest) =>
    call<ComposeResult>("compose_worksheet", { request }),
  composerSwap: (usedIds: number[], backupPoolIds: number[]) =>
    call<SwapResult>("composer_swap", {
      used_ids: usedIds,
      backup_pool_ids: backupPoolIds,
    }),
};
