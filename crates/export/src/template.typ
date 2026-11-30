// Hahn-Matek print template (ADR-008 §1 + "Typography" 2026-11-30, ADR-013). The exporter appends a generated body
// that calls these functions. Only the embedded fonts exist in the compiler's world; nothing here touches files,
// packages or dates.

#let hm-muted = luma(25%)        // "grey-black": still crisp on school photocopiers
#let hm-faint = luma(62%)        // dotted fill lines
#let hm-rule = 0.6pt
#let hm-tall-limit = 248mm      // tasks taller than this may break across pages (A4 minus 2 × 20 mm, minus slack)
#let hm-task-gap = 7mm          // between two tasks
#let hm-head-gap = 3.2mm        // extra space between the task heading and the statement (on top of a normal line gap)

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
  set par(justify: true, leading: 0.6em, spacing: 0.75em)
  show math.equation: set text(font: "New Computer Modern Math")
  show math.equation.where(block: true): set block(above: 2mm, below: 2mm)
  // Inline formulas never break across lines (e.g. `(x ∈ ℝ)` stays together).
  show math.equation.where(block: false): it => box(it)
  // Sub-parts a) b): consistent hanging indent, 1.8 mm between items.
  set enum(indent: 1mm, body-indent: 2mm, spacing: 1.8mm, tight: false)
  set list(indent: 1mm, body-indent: 2mm, spacing: 1.8mm)
  body
}

// ---------------------------------------------------------------- header

// A dotted fill line (optionally pre-filled) for header fields.
#let hm-fill(body) = box(width: 100%, height: 1.2em, stroke: (bottom: (paint: hm-faint, thickness: 0.6pt,
  dash: "dotted")), inset: (bottom: 1.5pt), align(bottom + left, body))

// `Label: ………… suffix` — label, flexible dotted fill, optional suffix (e.g. `/ 40`).
#let hm-field(label, value: none, suffix: none) = grid(
  columns: if suffix == none { (auto, 1fr) } else { (auto, 1fr, auto) },
  column-gutter: 1.5mm,
  align: bottom,
  label, hm-fill(if value == none { [] } else { value }),
  ..if suffix == none { () } else { (suffix,) },
)

// A field that is plain text (e.g. `Csoport: A`, `Munkaidő: 45 perc`).
#let hm-field-text(body) = box(height: 1.2em, align(bottom + left, body))

// The header fields in a tidy grid of `cols` equal columns (cells may span 2 columns).
#let hm-fields(cols, ..cells) = {
  v(2mm)
  grid(columns: (1fr,) * cols, column-gutter: 7mm, row-gutter: 3.2mm, align: bottom + left, ..cells)
}

// Small muted line above the title (school / teacher).
#let hm-top-line(left, right) = {
  grid(columns: (1fr, auto), align: (left + bottom, right + bottom),
    text(size: 9.5pt, fill: hm-muted, left), text(size: 9.5pt, fill: hm-muted, right))
  v(1mm)
}

#let hm-title(title, subtitle) = {
  v(2mm)
  align(center, text(size: 16pt, weight: "bold", title))
  if subtitle != none {
    v(-1.2mm)
    align(center, text(size: 12pt, style: "italic", subtitle))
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

// A task: bold heading (points on the same baseline), statement, answer space. Kept on one page
// (`breakable: false`) unless it is taller than a page.
#let hm-task(num, label, after: none, right: none, body) = {
  v(hm-task-gap, weak: true)
  let head = block(below: 0pt, above: 0pt, width: 100%, par(justify: false,
    [#strong(label)#if after != none [ #after]#if right != none [#h(1fr)#right]]))
  let content = {
    head
    v(hm-head-gap)
    body
  }
  layout(size => {
    let h = measure(content, width: size.width).height
    if h > hm-tall-limit {
      block(breakable: true, width: 100%, [#content#metadata(num) <hm-tall>])
    } else {
      block(breakable: false, width: 100%, content)
    }
  })
}

#let hm-figure(path, width, alt) = align(center, block(above: 3mm, below: 3mm,
  image(path, width: width, alt: alt)))

#let hm-placeholder(width, height) = align(center, block(above: 3mm, below: 3mm,
  width: width, height: height, stroke: (paint: hm-muted, thickness: 0.5pt, dash: "dashed")))

// ---------------------------------------------------------------- answer spaces

#let hm-answer(body) = block(above: 3.5mm, below: 0pt, width: 100%, body)

// Dotted full-width lines, 8.5 mm apart.
#let hm-lines(n) = hm-answer({
  for _ in range(n) {
    block(width: 100%, height: 8.5mm, above: 0pt, below: 0pt,
      stroke: (bottom: (paint: hm-muted, thickness: 0.5pt, dash: "dotted")))
  }
})

#let hm-blank-space(height) = hm-answer(block(width: 100%, height: height))

#let hm-answer-image(path, width) = hm-answer(align(center, image(path, width: width)))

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

// `Válasz: …………… unit`, right-aligned.
#let hm-short-answer(unit) = hm-answer(align(right, box(width: 85mm, grid(
  columns: if unit == none { (auto, 1fr) } else { (auto, 1fr, auto) },
  column-gutter: 1.5mm,
  align: bottom,
  [Válasz:], hm-fill([]),
  ..if unit == none { () } else { (unit,) },
))))

// ---------------------------------------------------------------- solutions sheet pieces

#let hm-source(label) = block(above: 2mm, below: 0pt, text(size: 8.5pt, fill: hm-muted, label))
#let hm-statement(body) = block(width: 100%, inset: (left: 3mm), stroke: (left: 0.6pt + hm-muted),
  text(size: 0.9em, body))
#let hm-solution-label() = block(above: 3mm, below: 1.5mm, text(size: 0.9em, weight: "bold")[Megoldás:])
#let hm-no-solution() = text(fill: hm-muted, style: "italic")[Ehhez a feladathoz még nincs megoldás.]
