/**
 * Typed wrappers for every IPC command (table in `crates/app/src/lib.rs`, ADR-015).
 * Types come from `../bindings` (generated from Rust by ts-rs — never edit those by hand).
 */
import type { AiSettings } from "../bindings/AiSettings";
import type { AiSettingsView } from "../bindings/AiSettingsView";
import type { AppStatus } from "../bindings/AppStatus";
import type { ConnectionResult } from "../bindings/ConnectionResult";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import type { ExportRequest } from "../bindings/ExportRequest";
import type { ExportResult } from "../bindings/ExportResult";
import type { Facets } from "../bindings/Facets";
import type { GroupBResult } from "../bindings/GroupBResult";
import type { ModelSolutionResult } from "../bindings/ModelSolutionResult";
import type { Normalized } from "../bindings/Normalized";
import type { NormalizedDoc } from "../bindings/NormalizedDoc";
import type { Problem } from "../bindings/Problem";
import type { ProblemInput } from "../bindings/ProblemInput";
import type { Progress } from "../bindings/Progress";
import type { ProviderKind } from "../bindings/ProviderKind";
import type { RenderedDiagram } from "../bindings/RenderedDiagram";
import type { SaveProblemResult } from "../bindings/SaveProblemResult";
import type { SearchPage } from "../bindings/SearchPage";
import type { SearchQuery } from "../bindings/SearchQuery";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import type { SheetItem } from "../bindings/SheetItem";
import type { Source } from "../bindings/Source";
import type { Tier } from "../bindings/Tier";
import type { VennRegion } from "../bindings/VennRegion";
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
  searchProblems: (query: SearchQuery) => call<SearchPage>("search_problems", { query }),
  getProblem: (id: number) => call<Problem>("get_problem", { id }),
  saveProblem: (input: ProblemInput) => call<SaveProblemResult>("save_problem", { input }),
  deleteProblem: (id: number) => call<null>("delete_problem", { id }),
  facets: () => call<Facets>("facets"),

  // Math (single normalizer in Rust — never normalize in the UI, INV-02)
  normalizeMath: (latex: string) => call<Normalized>("normalize_math", { latex }),
  normalizeDoc: (doc: JsonValue) => call<NormalizedDoc>("normalize_doc", { doc }),

  // Worksheets
  listWorksheets: () => call<WorksheetSummary[]>("list_worksheets"),
  getWorksheet: (id: number) => call<Worksheet>("get_worksheet", { id }),
  latestDraft: () => call<Worksheet | null>("latest_draft"),
  saveWorksheet: (worksheet: Worksheet) => call<Worksheet>("save_worksheet", { worksheet }),
  deleteWorksheet: (id: number) => call<null>("delete_worksheet", { id }),
  duplicateWorksheet: (id: number) => call<Worksheet>("duplicate_worksheet", { id }),

  // Diagrams
  renderDiagram: (spec: DiagramSpec) => call<RenderedDiagram>("render_diagram", { spec }),
  vennRegions: (spec: DiagramSpec) => call<VennRegion[]>("venn_regions", { spec }),
  defaultDiagram: (kind: DiagramSpec["kind"]) => call<DiagramSpec>("default_diagram", { kind }),
  assetDataUrl: (path: string) => call<string>("asset_data_url", { path }),

  // Export
  exportPdf: (request: ExportRequest) => call<ExportResult>("export_pdf", { request }),
  exportDocx: (request: ExportRequest) => call<ExportResult>("export_docx", { request }),

  // AI
  getAiSettings: () => call<AiSettingsView>("get_ai_settings"),
  saveAiSettings: (settings: AiSettings) => call<AiSettingsView>("save_ai_settings", { settings }),
  setApiKey: (provider: ProviderKind, key: string | null) => call<AiSettingsView>("set_api_key", { provider, key }),
  testAiConnection: (tier: Tier) => call<ConnectionResult>("test_ai_connection", { tier }),
  generateGroupB: (items: SheetItem[]) => call<GroupBResult>("generate_group_b", { items }),
  generateModelSolution: (item: SheetItem) => call<ModelSolutionResult>("generate_model_solution", { item }),
  onGroupBProgress: (cb: (p: Progress) => void) => onEvent<Progress>("group_b_progress", cb),
};
