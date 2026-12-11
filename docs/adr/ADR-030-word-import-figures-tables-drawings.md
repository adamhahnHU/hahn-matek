# ADR-030 — Word import: displayable figures, real tables, drawn shapes, typed formulas

- Status: Accepted
- Date: 2026-12-11
- Context: teacher report after importing his own worksheets; gap analysis
  `docs/research/2026-12-08-teacher-word-corpus-gap-analysis.md` (P0/3, P1/5, P2/11, P2/14).

## Context

After importing real Word worksheets the teacher saw *"Az ábra most nem jeleníthető meg."* in place of pictures, all
tables flattened into loose lines, figures drawn with Word's own shapes silently missing, and `a_n` / `a` + subscript
`n` left as text. Root causes found in `crates/export/src/docx_import`:

1. **Pictures stored in formats nothing can show.** EMF/WMF (every pasted Excel table or chart, and the preview of
   every embedded object), TIFF were copied as they were. `asset_data_url` has no mime type for them (the UI gets an
   error → *figureMissing*), and the Typst/`.docx` exporters only accept PNG, JPEG and SVG, so GIF/BMP also failed in
   print. Unknown formats were dropped without a word, linked pictures (`r:link`, external relationships) too,
   VML `v:imagedata o:relid` was not read, and only the first picture of a `w:pict` / of a drawing group was kept.
2. **Tables were always flattened** (one paragraph per cell), except a 1×2 "text | picture" layout table.
3. **Native drawings** (VML / DrawingML shapes, groups, canvases, text boxes) only produced a warning.
4. **Typed formulas**: Word script runs were turned into Unicode digits when possible and plain letters otherwise
   (`a` + subscript `n` → `an`), `a_n` / `q^n` stayed text.

## Decision

### §1 Pictures always become PNG, JPEG or SVG (`docx_import::images`)
- PNG/JPEG/SVG are kept. GIF/BMP/TIFF/WebP are decoded with the `image` crate (already a workspace dependency with
  these decoders) and re-encoded as PNG.
- EMF/WMF are converted by a **pure-Rust metafile interpreter** (`docx_import::metafile`, no new dependency, no
  external process — ADR-008/INV-04) to SVG: lines, poly(poly)lines/polygons, Béziers, rectangles, rounded
  rectangles, ellipses, arcs/chords/pies, GDI paths, `EXTTEXTOUT`/`TEXTOUT` (WMF text decoded as Windows-1250 for
  Central European fonts), pens/brushes/fonts, mapping modes, window/viewport, world transforms and DIB bitmaps
  (`STRETCHDIBITS`, `BITBLT`, `STRETCHBLT`, `SETDIBITSTODEVICE`, WMF `STRETCHDIB`/`DIBSTRETCHBLT`/`DIBBITBLT`/
  `SETDIBTODEV`) decoded to PNG and embedded. A metafile that is only a bitmap is returned as that PNG.
  Clipping, ROPs, regions and EMF+-only records are ignored; skipping something visible marks the result *partial*.
- When conversion fails (or the format is unknown) the figure becomes a **placeholder SVG** with a short Hungarian
  notice, the original file is still written next to it in `assets/import/`, and the import carries a warning
  (`LEGACY_IMAGE_HU`; *partial* → `LEGACY_IMAGE_PARTIAL_HU`). Linked pictures warn (`LINKED_IMAGE_HU`).
- Pictures imported before this change are fixed on the fly: `asset_data_url` (app) and the exporters' asset
  resolver call `images::to_web_image` for EMF/WMF/TIFF/GIF/BMP/WebP bytes.

### §2 Tables (`Walker::table`)
- 2-column tables whose every row is "text | picture-only" → wrapped figures beside the text (ADR-026, now any
  number of rows).
- Tables whose non-empty cells each hold one picture with at most a short caption → a `figureRow` per row (ADR-028)
  or a captioned figure.
- One-column tables (frames), nested tables and tables whose cells hold whole problems (a problem label with a
  statement, or level-0 Word numbering) → paragraphs as before, so problem splitting is unchanged.
- Everything else → a `table` block. Editor cells hold paragraphs only (`SimpleTableCell`), so display maths becomes
  an inline formula in the cell, and pictures in data cells are placed right after the table. `gridSpan` adds empty
  cells; the first row is a header row when Word marks it (`w:tblHeader`) or it is all bold.

### §3 Native drawings → one SVG picture per paragraph (`docx_import::shapes`, `svgout`)
- VML: `v:group` (coordorigin/coordsize, nesting), `v:line`, `v:polyline`, `v:curve`, `v:rect`, `v:roundrect`,
  `v:oval`, `v:arc`, `v:shape` with its own path or its `v:shapetype` path (VML path language m/l/c/x/e/t/r/v/qx/qy/
  at/ar/wa/wr; formulas `@n` fall back to known `o:spt` geometries), `v:textbox` text, stroke colour/weight/dash/
  arrowheads, fill, rotation and flips, pictures inside groups.
- DrawingML: `wps:wsp` with `prstGeom` (line, connectors, rect, roundRect, ellipse, triangle, rtTriangle, diamond,
  parallelogram, trapezoid, hexagon, pentagon, octagon, plus, rightArrow) or `custGeom` (moveTo/lnTo/cubicBezTo/
  quadBezTo/arcTo/close), `wpg:wgp` groups (chOff/chExt), `wpc:wpc` canvases, `wps:txbx` text, `a:ln` (width,
  colour, dash, head/tail ends), fills (solid, gradient → first stop, pattern → foreground), theme colours mapped to
  the default Office palette, pictures inside groups.
- All drawings of one paragraph (separate floating shapes and text-box labels anchored together) are merged into one
  scene, written as an SVG asset (`assets/import/<sha>.svg`, explicit stroke/fill on every shape, white background).
- An `mc:AlternateContent` whose fallback holds a rendered picture keeps that picture (more faithful than our
  conversion). Charts, SmartArt, ink, WordArt and anything skipped mark the drawing *partial* → warning
  `NATIVE_DRAWING_PARTIAL_HU` (*"Az eredeti fájlban rajzolt ábra volt, ezt nem tudtuk teljesen átvenni. …"*);
  nothing convertible at all → `NATIVE_DRAWING_HU` as before. Never silent.

### §4 Typed formulas (`docx_import::plain_math`)
- Word superscript/subscript runs become `Script` items; at the end of each paragraph they and typed `_`/`^`/Unicode
  scripts are resolved: a whitespace-free chunk made only of maths characters and single letters (`a_{n+1}=a_n+d`,
  `27x–3x²–42=0`) becomes one formula; otherwise only `base_script` spots whose base is a lone letter (or a number
  before `^`) that does not continue a word. Identifiers (`file_name`, `x_max`), file names (`a_1.docx`), URLs and
  units (`cm²`, `5 m²`) stay text. The output is raw LaTeX that `hm-math-core` normalizes like every other formula
  (decimal comma, `\cdot`), so no notation rule is duplicated.

### Source-coded labels
`N/YYMMDD/k.)` labels were already recognised (ADR-024 §2, `hm_store::exam_ref::parse_label`, test
`source_coded_labels_start_problems_and_keep_the_code`); a 6-digit-date regression test was added.

## Consequences
- Every imported figure is displayable in the bank, the editor, the PDF and the `.docx` export.
- SVGs from metafiles with bitmaps embed PNG `data:` URLs: the WebView and Typst show them; the `.docx` writer's PNG
  fallback is rasterized with `resvg` without raster-image support, so Word versions without SVG support may show the
  vector part only (backlog).
- Converted drawings are static pictures, not editable diagrams (a later "convert to Diagram Studio figure" step is
  in the backlog).
