/** Figure image loading with a shared cache (parametric specs by JSON, assets by path). */
import { api } from "../api/commands";
import type { Figure } from "../bindings/Figure";

export interface FigureImage {
  src: string;
  alt: string | null;
  /** Natural width in CSS px when known (rendered SVG viewBox). */
  width: number | null;
}

const pending = new Map<string, Promise<FigureImage | null>>();
const done = new Map<string, FigureImage | null>();

function keyOf(f: Figure): string {
  return f.kind === "parametric" ? `p:${JSON.stringify(f.spec)}` : `a:${f.path}`;
}

/** Synchronous cache hit (`undefined` = not loaded yet) so remounted virtual rows never flash a skeleton. */
export function peekFigure(f: Figure): FigureImage | null | undefined {
  return done.get(keyOf(f));
}

export function loadFigure(f: Figure): Promise<FigureImage | null> {
  const key = keyOf(f);
  const existing = pending.get(key);
  if (existing) return existing;
  const p = (async (): Promise<FigureImage | null> => {
    try {
      if (f.kind === "parametric") {
        const r = await api.renderDiagram(f.spec);
        return {
          src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(r.svg)}`,
          alt: r.alt_hu || null,
          width: r.width || null,
        };
      }
      // Figures of an import draft (not yet saved) carry their image inline.
      if (f.path.startsWith("data:image/")) return { src: f.path, alt: f.alt_hu, width: null };
      return { src: await api.assetDataUrl(f.path), alt: f.alt_hu, width: null };
    } catch {
      return null;
    }
  })().then((img) => {
    if (img) done.set(key, img);
    else pending.delete(key); // allow a retry next time the figure mounts
    return img;
  });
  pending.set(key, p);
  return p;
}
