import type { AiCallRecord } from "../bindings/AiCallRecord";

export interface CallSummary {
  calls: number;
  failed: number;
  input: number;
  output: number;
  thinking: number;
}

/** Totals over the listed calls (the status line of the Hibakeresés tab). */
export function callSummary(records: readonly AiCallRecord[]): CallSummary {
  const s: CallSummary = { calls: records.length, failed: 0, input: 0, output: 0, thinking: 0 };
  for (const r of records) {
    if (r.error) s.failed += 1;
    s.input += r.input_tokens;
    s.output += r.output_tokens;
    s.thinking += r.thinking_tokens;
  }
  return s;
}

/** `14:05:09` in local time. */
export function formatTime(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** `850 ms`, `12,4 s` (Hungarian decimal comma). */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
}

/** Pretty-printed parsed answer, or an empty string when there is none. */
export function prettyData(value: unknown): string {
  if (value === null || value === undefined) return "";
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}
