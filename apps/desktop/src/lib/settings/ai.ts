/** Pure helpers for Settings → Mesterséges intelligencia (unit-tested). */
import type { AiSettingsView } from "../bindings/AiSettingsView";
import type { CustomModel } from "../bindings/CustomModel";
import type { KeyStatus } from "../bindings/KeyStatus";
import type { ProviderKind } from "../bindings/ProviderKind";
import { hu } from "../i18n/hu";

const MODELS = hu.settings.ai.models as Record<string, { name: string; desc: string }>;

/** Hungarian name + description of a built-in model; unknown ids get a neutral label. */
export function modelText(model: string): { name: string; desc: string } {
  return MODELS[model] ?? { name: hu.settings.ai.customModel, desc: "" };
}

// ---------------------------------------------------------------------------------------------------------------
// Model registry (owner-facing: exact model ids and base URLs are shown here on purpose)

export type Vendor = "gemini" | "deepseek" | "anthropic" | "other";
export const VENDORS: Vendor[] = ["gemini", "deepseek", "anthropic", "other"];

export const VENDOR_URL: Record<Vendor, string> = {
  gemini: "https://generativelanguage.googleapis.com",
  deepseek: "https://api.deepseek.com",
  anthropic: "https://api.anthropic.com",
  other: "",
};

export const DEEPSEEK_HOST = "api.deepseek.com";

export function vendorProvider(v: Vendor): ProviderKind {
  return v === "gemini" ? "gemini" : v === "anthropic" ? "anthropic" : "open_ai_compatible";
}

/** Lower-cased `host[:port]` of a URL (mirrors `hm_ai::secrets::host_of`). */
export function hostOfUrl(url: string): string {
  const t = url.trim();
  const rest = t.includes("://") ? t.slice(t.indexOf("://") + 3) : t;
  const authority = rest.split(/[/?#]/)[0] ?? "";
  return (authority.split("@").pop() ?? "").toLowerCase();
}

export function vendorOf(provider: ProviderKind, baseUrl: string): Vendor {
  if (provider === "gemini") return "gemini";
  if (provider === "anthropic") return "anthropic";
  return hostOfUrl(baseUrl) === DEEPSEEK_HOST ? "deepseek" : "other";
}

export interface ModelEntry {
  /** `provider|base_url|model` — select value and identity. */
  key: string;
  provider: ProviderKind;
  base_url: string;
  model: string;
  vision: boolean;
  vendor: Vendor;
  /** Set for owner-added models. */
  customId?: string;
  label?: string;
}

export function entryKey(provider: ProviderKind, baseUrl: string, model: string): string {
  return `${provider}|${baseUrl.trim().replace(/\/+$/, "").toLowerCase()}|${model.trim()}`;
}

/** Built-in table (deduplicated across tiers) followed by the owner's custom models, plus any configured model that is in neither. */
export function modelEntries(view: AiSettingsView): ModelEntry[] {
  const out = new Map<string, ModelEntry>();
  const add = (e: Omit<ModelEntry, "key" | "vendor">) => {
    const key = entryKey(e.provider, e.base_url, e.model);
    if (!out.has(key)) out.set(key, { ...e, key, vendor: vendorOf(e.provider, e.base_url) });
  };
  for (const m of view.models) add({ provider: m.provider, base_url: m.base_url, model: m.model, vision: m.vision });
  for (const c of view.settings.custom_models ?? []) add({ provider: c.provider, base_url: c.base_url, model: c.model, vision: c.vision, customId: c.id, ...(c.label ? { label: c.label } : {}) });
  const s = view.settings;
  for (const c of [s.fast, s.reasoning, s.fast_fallback, s.reasoning_fallback]) {
    if (c) add({ provider: c.provider, base_url: c.base_url, model: c.model, vision: c.provider !== "open_ai_compatible" });
  }
  return [...out.values()];
}

export interface ModelDraft {
  vendor: Vendor;
  model: string;
  base_url: string;
  vision: boolean;
  label: string;
}

export function emptyDraft(vendor: Vendor = "gemini"): ModelDraft {
  return { vendor, model: "", base_url: VENDOR_URL[vendor], vision: vendor !== "other", label: "" };
}

export type DraftErrors = { model?: "required" | "duplicate"; base_url?: "required" | "invalid" };

/** Validates the "Új modell hozzáadása" form: non-empty exact name, usable address, unique model. */
export function validateDraft(d: ModelDraft, existing: ModelEntry[]): DraftErrors {
  const e: DraftErrors = {};
  const model = d.model.trim();
  const url = d.base_url.trim();
  if (!model) e.model = "required";
  if (!url) e.base_url = "required";
  else if (!/^https?:\/\/[^\s/]+/i.test(url)) e.base_url = "invalid";
  if (!e.model && !e.base_url) {
    const key = entryKey(vendorProvider(d.vendor), url, model);
    if (existing.some((m) => m.key === key)) e.model = "duplicate";
  }
  return e;
}

export function toCustomModel(d: ModelDraft, id: string): CustomModel {
  const label = d.label.trim();
  const base: CustomModel = { id, provider: vendorProvider(d.vendor), base_url: d.base_url.trim().replace(/\/+$/, ""), model: d.model.trim(), vision: d.vision };
  return label ? { ...base, label } : base;
}

export function newId(): string {
  const c = globalThis.crypto;
  if (c && typeof c.randomUUID === "function") return c.randomUUID();
  return `m-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

/** Stable id of a key slot: provider-wide (`host` undefined) or per host. */
export function slotId(k: Pick<KeyStatus, "provider" | "host">): string {
  return `${k.provider}|${k.host ?? ""}`;
}
