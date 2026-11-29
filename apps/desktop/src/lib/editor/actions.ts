/** Editor-side helpers around IPC calls that must never break the editing flow. */
import { api } from "../api/commands";
import type { JsonValue } from "../bindings/serde_json/JsonValue";

/** Backend normalization of a whole document (INV-02); on failure the document is kept as typed. */
export async function normalizeDocSafe(doc: JsonValue): Promise<JsonValue> {
  try {
    return (await api.normalizeDoc(doc)).doc;
  } catch {
    return doc;
  }
}
