/** Zoom steps of the print preview (percent of an A4 page at 96 dpi = 794 px); `ZOOM_FIT` = fit the window width. */
export const ZOOM_FIT = 0;
export const ZOOM_STEPS = [50, 75, 100, 125, 150, 200] as const;
const A4_PX = 794;

/** The next zoom step in direction `dir` (from fit-width: starts at 100 %). */
export function nextZoom(current: number, dir: -1 | 1): number {
  if (current === ZOOM_FIT) return 100;
  const i = ZOOM_STEPS.findIndex((z) => z >= current);
  const at = i < 0 ? ZOOM_STEPS.length - 1 : i;
  return ZOOM_STEPS[Math.max(0, Math.min(ZOOM_STEPS.length - 1, at + dir))]!;
}

/** Page width in CSS pixels for a zoom level (`null` = fit the available width). */
export function zoomWidthPx(zoom: number): number | null {
  return zoom === ZOOM_FIT ? null : Math.round((A4_PX * zoom) / 100);
}
