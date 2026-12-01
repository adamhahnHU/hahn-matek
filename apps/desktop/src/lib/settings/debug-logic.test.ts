import { describe, expect, it } from "vitest";

import type { AiCallRecord } from "../bindings/AiCallRecord";
import { callSummary, formatDuration, prettyData } from "./debug-logic";

function rec(over: Partial<AiCallRecord>): AiCallRecord {
  return {
    id: 1n,
    started_at_ms: 0,
    duration_ms: 1200,
    task: "group_b_mutation",
    kind: "complete",
    provider: "gemini",
    model: "gemini-4-hydrogen",
    thinking: "medium",
    fallback: false,
    prompt_id: "variant.numbers_only.v2",
    attempt: 1,
    error: null,
    http_status: 200,
    finish_reason: "STOP",
    input_tokens: 100,
    output_tokens: 20,
    thinking_tokens: 5,
    cached_input_tokens: 0,
    user_text: "",
    response_text: "",
    parsed_json: null,
    validation_errors: [],
    ...over,
  };
}

describe("debug tab logic", () => {
  it("sums tokens and counts failures", () => {
    const s = callSummary([rec({}), rec({ error: "bad_response", input_tokens: 50, output_tokens: 0, thinking_tokens: 0 })]);
    expect(s).toEqual({ calls: 2, failed: 1, input: 150, output: 20, thinking: 5 });
  });

  it("formats durations with a decimal comma", () => {
    expect(formatDuration(850)).toBe("850 ms");
    expect(formatDuration(12_400)).toBe("12,4 s");
  });

  it("pretty-prints parsed answers", () => {
    expect(prettyData(null)).toBe("");
    expect(prettyData({ a: 1 })).toBe('{\n  "a": 1\n}');
  });
});
