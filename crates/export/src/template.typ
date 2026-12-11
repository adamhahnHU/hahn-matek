// Hahn-Matek print template (ADR-008 §1 + "Typography" 2026-11-30, ADR-013). The exporter appends a generated body
// that calls these functions. Only the embedded fonts exist in the compiler's world; nothing here touches files,
// packages or dates.

#let hm-muted = luma(25%)        // "grey-black": still crisp on school photocopiers
#let hm-faint = luma(62%)        // dotted fill lines
#let hm-rule = 0.6pt
#let hm-tall-limit = 248mm      // tasks taller than this may break across pages (A4 minus 2 × 20 mm, minus slack)
#let hm-task-gap = 7mm          // between two tasks
#let hm-head-gap = 2.8mm        // between the task heading and the statement
#let hm-divider = luma(78%)     // thin rule between tasks on the solution sheet

#let hm-setup(two-columns: false, font-size: 11pt, page-numbers: true, body) = {
  set document(date: none)
  set page(
    paper: "a4",
    margin: 20mm,
    columns: if two-columns { 2 } else { 1 },
    footer: if page-numbers {
      context align(center, text(size: 9pt, fill: hm-muted,
        str(counter(page).get().first()) + ". oldal / " + str(counter(page).final().first())))
    } else { none },
  )
  set columns(gutter: 8mm)
  set text(font: "Libertinus Serif", size: font-size, lang: "hu", region: "HU")
  // Narrow columns stay ragged-right: justified 85 mm lines open ugly word gaps.
  set par(justify: not two-columns, leading: 0.6em, spacing: 0.75em)
  show math.equation: set text(font: "New Computer Modern Math")
  show math.equation.where(block: true): set block(above: 2mm, below: 2mm)
  // Keep short inline formulas together (e.g. `(x ∈ ℝ)`), while letting long equations wrap cleanly instead of clipping.
  show math.equation.where(block: false): it => context {
    if measure(it).width <= 65mm { box(it) } else { it }
  }
  // Sub-parts a) b): flush with the text, hanging indent, 1.8 mm between items.
  set enum(indent: 0mm, body-indent: 2.4mm, spacing: 1.8mm, tight: false)
  set list(indent: 0.6mm, body-indent: 2.4mm, spacing: 1.8mm)
  body
}

// ---------------------------------------------------------------- header

// A dotted fill line (optionally pre-filled) for header fields.
#let hm-fill(body) = box(width: 100%, height: 1.2em, stroke: (bottom: (paint: hm-faint, thickness: 0.6pt,
  dash: "dotted")), inset: (bottom: 1.5pt), align(bottom + left, body))

// `Label: ………… suffix` — used by the answer space of short answers.
#let hm-field(label, value: none, suffix: none) = grid(
  columns: if suffix == none { (auto, 1fr) } else { (auto, 1fr, auto) },
  column-gutter: 1.5mm,
  align: bottom,
  label, hm-fill(if value == none { [] } else { value }),
  ..if suffix == none { () } else { (suffix,) },
)

// One header cell (ADR-018 §3). `style`: "line" (label + dotted fill line), "box" (label + 8 mm rectangle; a
// grade is a 10 mm square) or "text" (label + value as running text). `al` only matters for "text".
#let hm-cell(style, label: none, value: none, suffix: none, bold: false, al: left, square: false) = {
  let val = if value == none { [] } else if bold { strong[#value] } else { [#value] }
  let cols = ()
  let cells = ()
  if style == "text" {
    align(al, [#if label != none [#label ]#val#if suffix != none [ #suffix]])
  } else {
    if label != none { cols.push(auto); cells.push([#label]) }
    if style == "line" {
      cols.push(1fr)
      cells.push(hm-fill(val))
      if suffix != none { cols.push(auto); cells.push([#suffix]) }
      grid(columns: cols, column-gutter: 1.5mm, align: bottom, ..cells)
    } else if square {
      cols.push(auto)
      cells.push(box(width: 8mm, height: 8mm, stroke: hm-rule, align(center + horizon, val)))
      grid(columns: cols, column-gutter: 1.5mm, align: horizon, ..cells)
    } else {
      cols.push(1fr)
      cells.push(box(width: 100%, height: 7mm, stroke: hm-rule, inset: (x: 2mm),
        align(horizon, grid(columns: (1fr, auto), column-gutter: 1.5mm, val, if suffix == none { [] } else { suffix }))))
      grid(columns: cols, column-gutter: 1.5mm, align: horizon, ..cells)
    }
  }
}

// A row of header cells; `weights` become `fr` columns. `valign`: "horizon" when the row holds a box.
#let hm-hrow(weights, valign, ..cells) = {
  v(2.6mm)
  grid(columns: weights.map(w => w * 1fr), column-gutter: 6mm, align: valign, ..cells.pos())
}

// The points table: heading row, `Max.` row, empty `Elért` row.
#let hm-score-table(cw, heads, maxs) = {
  v(2.6mm)
  align(center, table(
    columns: (15mm,) + (cw,) * heads.len(),
    rows: (auto, auto, 8mm),
    align: center + horizon,
    stroke: 0.6pt,
    inset: (x: 0.8mm, y: 1.4mm),
    text(size: 0.9em)[], ..heads.map(h => text(size: 0.9em, strong(h))),
    text(size: 0.9em)[Max.], ..maxs.map(m => text(size: 0.9em, m)),
    text(size: 0.9em)[Elért], ..heads.map(_ => []),
  ))
}

#let hm-title(title, subtitle, size: 16pt, al: center) = {
  v(2mm)
  align(al, text(size: size, weight: "bold", title))
  if subtitle != none {
    v(-1.2mm)
    align(al, text(size: size * 0.75, style: "italic", subtitle))
  }
}

#let hm-total(points) = text(size: 0.95em)[Összesen: #strong(str(points)) pont]

#let hm-header-rule() = {
  v(3mm)
  line(length: 100%, stroke: 0.8pt)
  v(2mm)
}

// ---------------------------------------------------------------- tasks

// `(7 pont)` on the right, `__ / 7 p` score box.
#let hm-points(points) = text(size: 0.95em)[(#str(points) pont)]
#let hm-scorebox(points) = box(stroke: 0.6pt, inset: (x: 1.6mm, y: 1.1mm), baseline: 1.1mm,
  text(size: 0.95em)[#h(9mm)/ #str(points) p])

// Muted source tag on the heading line of the solution sheet (`Sokszínű 10. • 145/8`).
#let hm-source-tag(label) = text(size: 8.5pt, fill: hm-muted, label)

// A task: bold heading (points on the same baseline), statement, answer space. Kept on one page
// (`breakable: false`) unless it is taller than a page, OR it is the first task and taller than the remaining space
// under the header on Page 1 (preventing an empty first page with only the header).
#let hm-task(num, label, after: none, right: none, meta: none, divider: false, body) = {
  v(hm-task-gap, weak: true)
  let head = block(below: 0pt, above: 0pt, width: 100%, sticky: true, par(justify: false,
    [#strong(label)#if after != none [ #after]#if meta != none [#h(2.5mm)#meta]#if right != none [#h(1fr)#right]]))
  let content = {
    // The rule travels with the task, so it is never left alone at the bottom of a page.
    if divider {
      block(above: 0pt, below: 3mm, sticky: true, line(length: 100%, stroke: 0.4pt + hm-divider))
    }
    head
    v(hm-head-gap)
    body
  }
  context {
    let pos = here().position()
    let avail = page.height - 20mm - pos.y
    layout(size => {
      let h = measure(content, width: size.width).height
      if h > hm-tall-limit {
        block(breakable: true, width: 100%, [#content#metadata(num) <hm-tall>])
      } else if num == 1 and pos.page == 1 and h > avail {
        block(breakable: true, width: 100%, content)
      } else {
        block(breakable: false, width: 100%, content)
      }
    })
  }
}

// A caption (ADR-028) is centered under the figure, smaller, and never separated from it by a page break.
#let hm-caption(body) = align(center, text(size: 0.88em, body))

// `alignment: none` = the bare figure block (used inside `hm-wrap`, which places it itself).
#let hm-align(alignment, body) = if alignment == none { body } else { align(alignment, body) }

#let hm-figure(path, width, alt, alignment: center, caption: none) = if caption == none {
  hm-align(alignment, block(above: 3mm, below: 3mm, image(path, width: width, alt: alt)))
} else {
  hm-align(alignment, block(above: 3mm, below: 3mm, breakable: false, width: width, {
    image(path, width: width, alt: alt)
    v(1.5mm)
    hm-caption(caption)
  }))
}

#let hm-placeholder(width, height, alignment: center, caption: none) = if caption == none {
  hm-align(alignment, block(above: 3mm, below: 3mm,
    width: width, height: height, stroke: (paint: hm-muted, thickness: 0.5pt, dash: "dashed")))
} else {
  hm-align(alignment, block(above: 3mm, below: 3mm, breakable: false, width: width, {
    block(width: width, height: height, stroke: (paint: hm-muted, thickness: 0.5pt, dash: "dashed"))
    v(1.5mm)
    hm-caption(caption)
  }))
}

// Text wrapped around a figure (ADR-026, block-level). `units` are `(body, after)` pairs: a paragraph or one list
// item, and the answer space printed under it (`none` if it has none). Greedy rule, the same as the editor's
// (`crates/export/tests/fixtures/wrap_vectors.json`): units go beside the figure while the text so far is lower than
// the figure; a later unit that would end more than `max(¼ figure height, 2,4 em)` below it continues at full width,
// and a unit with an answer space is the last one beside (the answer starts below the figure). The figure and the text
// beside it stay on one page. A column narrower than `min-text` prints the figure unwrapped.
#let hm-wrap(fig, side: right, gap: 4mm, min-text: 60mm, units) = layout(size => {
  let fsz = measure(fig)
  let col = size.width - fsz.width - gap
  let sp = par.spacing.to-absolute()
  let flow(us) = for u in us {
    block(above: sp, below: sp, u.at(0))
    if u.at(1) != none { u.at(1) }
  }
  // 0,5 pt tolerance: a figure exactly at the limit (text width − 64 mm) still wraps, as in the editor.
  if col < min-text - 0.5pt or units.len() == 0 {
    align(side, block(above: 3mm, below: 3mm, fig))
    flow(units)
    return
  }
  let slack = calc.max(fsz.height * 0.25, 2.4em.to-absolute())
  let n = 0
  let acc = 0pt
  while n < units.len() and acc < fsz.height {
    let h = measure(block(width: col, units.at(n).at(0))).height
    if n > 0 and acc + h > fsz.height + slack { break }
    acc += h + sp
    n += 1
    if units.at(n - 1).at(1) != none { break }
  }
  let beside = units.slice(0, n)
  let text-col = stack(spacing: sp, ..beside.map(u => block(width: col, u.at(0))))
  let cells = if side == right { (text-col, fig) } else { (fig, text-col) }
  let cols = if side == right { (col, fsz.width) } else { (fsz.width, col) }
  block(above: 3mm, below: sp, breakable: false, grid(columns: cols, column-gutter: gap, align: top, ..cells))
  if beside.last().at(1) != none { beside.last().at(1) }
  flow(units.slice(n))
})

// Several small figures side by side (ADR-028); more than fits wraps to the next grid row.
#let hm-figure-row(gap, cols, ..cells) = block(above: 3mm, below: 3mm, breakable: false, width: 100%,
  grid(columns: (1fr,) * cols, column-gutter: gap, row-gutter: gap, align: top, ..cells))

// Teacher-authored table inside a problem or solution statement.
#let hm-table(cols, ..cells) = block(above: 2.5mm, below: 2.5mm, width: 100%, table(
  columns: (1fr,) * cols,
  stroke: 0.6pt,
  inset: (x: 2mm, y: 1.5mm),
  align: left + horizon,
  ..cells,
))

// ---------------------------------------------------------------- answer spaces

#let hm-answer(body) = block(above: 3.5mm, below: 0pt, width: 100%, body)
#let hm-part-gap = 4.2mm        // after an answer space inside a sub-part, before the next part (ADR-019)

// An answer space printed inside a sub-part's list item (`a)` … then its room, then `b)`).
#let hm-part-answer(body) = {
  body
  v(hm-part-gap)
}

// Dotted full-width lines, 8.5 mm apart.
#let hm-lines(n) = hm-answer({
  for _ in range(n) {
    block(width: 100%, height: 8.5mm, above: 0pt, below: 0pt,
      stroke: (bottom: (paint: hm-muted, thickness: 0.5pt, dash: "dotted")))
  }
})

#let hm-blank-space(height) = hm-answer(block(width: 100%, height: height))

// `label`: a grey "Válasz:" over a drawn work area (number line, coordinate system), so it does not read as part of
// the task's own figure above it.
#let hm-answer-image(path, width, label: false) = hm-answer({
  if label { block(below: 1.2mm, sticky: true, text(fill: hm-muted)[Válasz:]) }
  align(center, image(path, width: width))
})

#let hm-grid-image(path, width) = hm-answer(image(path, width: width))

// Value table: first row given, second row empty (to fill in).
#let hm-value-table(cell, ..cells) = hm-answer(align(center, table(
  columns: (auto,) + (cell,) * (calc.quo(cells.pos().len(), 2) - 1),
  rows: (auto, 9mm),
  align: center + horizon,
  stroke: 0.6pt,
  inset: (x: 2mm, y: 1.6mm),
  ..cells,
)))

// `Válasz: …………… unit`, right-aligned in an 85 mm area. `label` replaces `Válasz:` (e.g. `B =`); `boxed` frames it
// like the result boxes of the érettségi (label left inside the frame, room to write, unit right).
#let hm-short-answer(unit, label: none, boxed: false) = {
  let row = grid(
    columns: if unit == none { (auto, 1fr) } else { (auto, 1fr, auto) },
    column-gutter: 1.5mm,
    align: bottom,
    if label == none [Válasz:] else { label }, hm-fill([]),
    ..if unit == none { () } else { (unit,) },
  )
  // 85 mm, or the whole width in a narrow column (two columns, inside a sub-part).
  hm-answer(layout(size => {
    let w = if size.width < 90mm { size.width } else { 85mm }
    align(right, if boxed {
      box(width: w, stroke: 0.7pt, inset: (x: 2.6mm, top: 3.6mm, bottom: 2.4mm), row)
    } else {
      box(width: w, row)
    })
  }))
}

// ---- structured answer spaces (ADR-027); `key` = the solution sheet's filled version

// `A helyes válasz betűjele:` and the érettségi box, right-aligned; the key letter sits in the box.
#let hm-choice(label: none, key: none) = hm-answer(align(right, box[
  #(if label == none [A helyes válasz betűjele:] else { label })#h(2.5mm)#box(width: 9mm, height: 9mm,
    stroke: 0.8pt, baseline: 2.6mm, align(center + horizon, if key == none [] else { strong(key) }))]))

// I/H grid for statements A, B, C, … (the student circles one). `key`: array of bools, the right answer circled.
#let hm-ring(body) = box(stroke: 0.7pt, radius: 50%, inset: (x: 1.3mm, y: 0.5mm), outset: (y: 0.6mm), body)
#let hm-true-false(count, key: none, cell: 13mm) = hm-answer(align(center, table(
  columns: (cell,) * count,
  align: center + horizon,
  stroke: 0.6pt,
  inset: (x: 1.5mm, y: 2mm),
  ..range(count).map(i => strong(str.from-unicode(65 + i))),
  ..range(count).map(i => {
    let k = if key == none or i >= key.len() { none } else { key.at(i) }
    let i-mark = if k == true { hm-ring[I] } else [I]
    let h-mark = if k == false { hm-ring[H] } else [H]
    [#i-mark#h(if cell < 11mm { 1mm } else { 2.5mm })#h-mark]
  }),
)))

// Fill-in table: `cells` row by row; `hdr` = per cell whether it is a header (shaded, bold). Blank cells are 9 mm tall.
#let hm-answer-table(cols, cells, hdr) = hm-answer(align(center, table(
  columns: (auto,) * cols,
  align: center + horizon,
  stroke: 0.6pt,
  inset: (x: 2.4mm, y: 1.6mm),
  ..cells.zip(hdr).map(((c, h)) => {
    let body = box(width: 0pt, height: 6mm) + box(c)
    if h { table.cell(fill: luma(94%), strong(body)) } else { body }
  }),
)))

// Box plot template: the five labelled cells (values or blank) above the scaled axis picture.
#let hm-box-plot(path, width, ..values) = hm-answer(align(center, {
  table(
    columns: (auto,) * 5,
    align: center + horizon,
    stroke: 0.6pt,
    inset: (x: 2mm, y: 1.6mm),
    ..("Minimum", "Alsó kvartilis", "Medián", "Felső kvartilis", "Maximum").map(l => text(size: 0.9em, l)),
    ..values.pos().map(v => box(height: 6mm, align(horizon, v))),
  )
  v(2mm)
  image(path, width: width)
}))

// Keys on the solution sheet: a small heading, then each filled space (with its sub-part label).
#let hm-keys-label() = block(above: 3.4mm, below: 1mm, sticky: true, text(weight: "bold")[Kitöltött válaszhelyek])
#let hm-key-part(label, body) = block(above: 1.6mm, below: 0pt, breakable: false, [#strong(label)#body])

// ---------------------------------------------------------------- solutions sheet pieces

// Source line under a task on the student sheet (only when the teacher asks for it).
#let hm-source(label) = block(above: 2mm, below: 0pt, text(size: 8.5pt, fill: hm-muted, label))
// The statement on the solution sheet: slightly smaller, set off by a thin rule on the left.
#let hm-statement(body) = block(width: 100%, above: 0pt, below: 0pt, inset: (left: 3.2mm, top: 0.4mm, bottom: 0.8mm),
  stroke: (left: 0.8pt + hm-faint), text(size: 0.92em, body))
#let hm-solution-label(official: false) = block(above: 3.4mm, below: 1.8mm, sticky: true, [
  #text(weight: "bold")[Megoldás]#if official [#h(2mm)#text(size: 8.5pt, fill: hm-muted)[(hivatalos javítási útmutató)]]
])
#let hm-no-solution() = text(fill: hm-muted, style: "italic")[Ehhez a feladathoz még nincs megoldás.]

// ---------------------------------------------------------------- official scoring guide (ADR-020)
// The javítási-értékelési útmutató in the solution sheet's language: thin rules, points right-aligned, italic muted
// notes, a heavier rule where a new "gondolati egység" starts, a closing `Összesen` row.

// `a) második megoldás` above a table (kept with it).
#let hm-guide-head(label, title, first: false) = block(above: if first { 1mm } else { 4mm }, below: 1.6mm, sticky: true, text(size: 0.95em)[
  #if label != none { strong(label) }#if label != none and title != none [ ]#if title != none { emph(title) }])

#let hm-guide-line = 0.4pt + hm-divider

// rows: dictionaries `(content: [..], points: "2 pont", note: [..] | none, unit: bool)`.
#let hm-guide-table(total: none, notes: true, ..rows) = {
  let cells = ()
  for (i, r) in rows.pos().enumerate() {
    if i > 0 {
      cells.push(table.hline(stroke: if r.unit { 1.1pt + hm-muted } else { hm-guide-line }))
    }
    cells.push(r.content)
    cells.push(align(right, box(text(size: 0.95em, r.points))))
    if notes {
      cells.push(if r.note == none { [] } else { text(size: 0.85em, style: "italic", fill: hm-muted, r.note) })
    }
  }
  if total != none {
    cells.push(table.hline(stroke: 0.6pt))
    cells.push(align(right, text(size: 0.95em)[Összesen:]))
    cells.push(align(right, box(text(size: 0.95em, strong(str(total) + " pont")))))
    if notes { cells.push([]) }
  }
  block(above: 0.8mm, below: 2mm, width: 100%, table(
    columns: if notes { (1fr, 16mm, 34mm) } else { (1fr, 16mm) },
    stroke: none,
    inset: (x: 2mm, y: 1.5mm),
    align: (x, y) => if x == 1 { right + top } else { left + top },
    table.hline(stroke: 0.6pt),
    table.vline(x: 1, stroke: hm-guide-line),
    ..if notes { (table.vline(x: 2, stroke: hm-guide-line),) } else { () },
    ..cells,
    table.hline(stroke: 0.6pt),
  ))
}

// `Megjegyzés: …` after a table.
#let hm-guide-remark(body) = block(above: 1.2mm, below: 1.6mm, text(size: 0.9em)[#emph[Megjegyzés:] #body])
