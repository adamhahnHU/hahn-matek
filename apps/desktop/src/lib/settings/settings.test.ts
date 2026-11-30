import { describe, expect, it } from "vitest";

import { emptyDraft, entryKey, hostOfUrl, modelEntries, toCustomModel, validateDraft, vendorOf } from "./ai";
import { modelText } from "./ai";
import type { AiSettingsView } from "../bindings/AiSettingsView";

const view = (): AiSettingsView => ({
  settings: {
    fast: { provider: "gemini", base_url: "https://generativelanguage.googleapis.com", model: "gemini-4-hydrogen", timeout_secs: 60 },
    reasoning: { provider: "gemini", base_url: "https://generativelanguage.googleapis.com", model: "gemini-4-hydrogen", timeout_secs: 180 },
    budget_mode: false,
    allow_fallback: true,
    custom_models: [],
  },
  keys: [],
  models: [
    { tier: "fast", role: "primary", provider: "gemini", base_url: "https://generativelanguage.googleapis.com", model: "gemini-4-hydrogen", vision: true },
    { tier: "reasoning", role: "primary", provider: "gemini", base_url: "https://generativelanguage.googleapis.com", model: "gemini-4-hydrogen", vision: true },
    { tier: "reasoning", role: "fallback", provider: "open_ai_compatible", base_url: "https://api.deepseek.com", model: "deepseek-v4-pro", vision: false },
  ],
  keyring_available: true,
});

describe("add-model form", () => {
  it("prefills the vendor address and requires one for Egyéb", () => {
    expect(emptyDraft("anthropic").base_url).toBe("https://api.anthropic.com");
    const d = emptyDraft("other");
    expect(d.base_url).toBe("");
    expect(d.vision).toBe(false);
    expect(validateDraft({ ...d, model: "x/y" }, [])).toEqual({ base_url: "required" });
  });
  it("requires a model name and a valid address", () => {
    expect(validateDraft(emptyDraft("gemini"), [])).toEqual({ model: "required" });
    expect(validateDraft({ ...emptyDraft("other"), model: "m", base_url: "localhost:8080" }, [])).toEqual({ base_url: "invalid" });
    expect(validateDraft({ ...emptyDraft("other"), model: "m", base_url: "http://localhost:8080" }, [])).toEqual({});
  });
  it("rejects duplicates of built-in and custom models, ignoring a trailing slash and surrounding spaces", () => {
    const entries = modelEntries(view());
    expect(entries).toHaveLength(2);
    expect(validateDraft({ ...emptyDraft("gemini"), model: " gemini-4-hydrogen " }, entries)).toEqual({ model: "duplicate" });
    expect(validateDraft({ ...emptyDraft("gemini"), model: "gemini-4-lithium" }, entries)).toEqual({});
    const v = view();
    v.settings.custom_models = [toCustomModel({ ...emptyDraft("other"), model: "a/b", base_url: "https://openrouter.ai/api/v1/" }, "id1")];
    const withCustom = modelEntries(v);
    expect(withCustom.find((e) => e.customId === "id1")?.key).toBe(entryKey("open_ai_compatible", "https://openrouter.ai/api/v1", "a/b"));
    expect(validateDraft({ ...emptyDraft("other"), model: "a/b", base_url: "https://openrouter.ai/api/v1" }, withCustom)).toEqual({ model: "duplicate" });
  });
  it("builds the custom model and derives vendor and host", () => {
    const m = toCustomModel({ ...emptyDraft("other"), model: " m ", base_url: " http://localhost:8080/ ", label: " " }, "id");
    expect(m).toEqual({ id: "id", provider: "open_ai_compatible", base_url: "http://localhost:8080", model: "m", vision: false });
    expect(hostOfUrl("https://OpenRouter.ai/api/v1")).toBe("openrouter.ai");
    expect(vendorOf("open_ai_compatible", "https://api.deepseek.com")).toBe("deepseek");
    expect(vendorOf("open_ai_compatible", "https://openrouter.ai/api/v1")).toBe("other");
  });
});
import { emptySource, kindFor, prepareSource, validateSource } from "./sources";

describe("source form", () => {
  it("derives the kind and generates a folded slug id", () => {
    const s = prepareSource({ ...emptySource(), title: "Sokszínű Matematika 11.", short_label: " Sokszínű 11. ", category: "feladatgyujtemeny", isbn: " " }, ["sokszinu-matematika-11"]);
    expect(s.id).toBe("sokszinu-matematika-11-2");
    expect(s.kind).toBe("textbook");
    expect(s.short_label).toBe("Sokszínű 11.");
    expect(s.isbn).toBeNull();
    expect(kindFor("egyeb")).toBe("own");
    expect(kindFor("erettsegi")).toBe("erettsegi");
  });
  it("requires exam data for Érettségi papers", () => {
    const e = validateSource({ ...emptySource(), title: "X", short_label: "X", category: "erettsegi", exam_year: 1850 });
    expect(e).toEqual({ exam_year: "year", exam_session: "required", exam_level: "required" });
    expect(validateSource({ ...emptySource(), category: "sajat" })).toEqual({ title: "required", short_label: "required" });
  });
  it("names models in Hungarian, never by raw id", () => {
    expect(modelText("gemini-4-carbon").desc).toBe("Legpontosabb (drágább) modell — csak fizetős kulccsal");
    expect(modelText("valami-uj-modell").name).not.toContain("valami");
  });
});
