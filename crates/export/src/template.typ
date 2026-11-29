// Hahn-Matek print template (ADR-008 §1, ADR-013). The exporter appends a generated body that calls these
// functions. Only the embedded fonts exist in the compiler's world; nothing here touches files, packages or dates.

#let hm-muted = luma(25%)        // "grey-black": still crisp on school photocopiers
#let hm-rule = 0.6pt
#let hm-tall-limit = 248mm      // tasks taller than this may break across pages (A4 minus 2 × 20 mm, minus slack)

#let hm-setup(two-columns: false, body) = {
  set document(date: none)
  set page(
    paper: "a4",
    margin: 20mm,
    columns: if two-columns { 2 } else { 1 },
    footer: context align(center, text(size: 9pt, fill: hm-muted,
      str(counter(page).get().first()) + ". oldal / " + str(counter(page).final().first()))),
  )
  set columns(gutter: 8mm)
  set text(font: "Libertinus Serif", size: 11.5pt, lang: "hu", region: "HU")
  set par(justify: true, leading: 0.62em, spacing: 0.85em)
  show math.equation: set text(font: "New Computer Modern Math")
  set enum(indent: 0pt, body-indent: 0.55em, spacing: 0.75em)
  set list(indent: 0.3em, body-indent: 0.55em)
  body
}

// One blank (or pre-filled) header cell with a crisp bottom rule.
#let hm-blank(body) = box(width: 100%, height: 1.25em, stroke: (bottom: hm-rule), inset: (bottom: 2pt),
  align(bottom + left, body))

#let hm-title(title, subtitle) = {
  v(4mm)
  align(center, text(size: 16pt, weight: "bold", title))
  if subtitle != none {
    v(-1.5mm)
    align(center, text(size: 12pt, style: "italic", subtitle))
  }
}

#let hm-points(points) = if points != none [(#str(points) pont)]

#let hm-total(points) = text(size: 10.5pt)[Összesen: #strong(str(points)) pont]

#let hm-header-rule() = {
  v(1mm)
  line(length: 100%, stroke: 0.8pt)
  v(1mm)
}

#let hm-heading(num, points) = grid(
  columns: (1fr, auto),
  align: (left + bottom, right + bottom),
  [#strong(str(num) + ".") feladat],
  text(size: 10.5pt, hm-points(points)),
)

#let hm-answer-lines(n) = {
  for _ in range(n) {
    block(width: 100%, height: 7.5mm, above: 0pt, below: 0pt,
      stroke: (bottom: (paint: hm-muted, thickness: 0.5pt, dash: "dotted")))
  }
}

// A task: kept on one page (`breakable: false`) unless it is taller than a page.
#let hm-task(num, points, body) = {
  v(4.5mm, weak: true)
  let content = {
    hm-heading(num, points)
    v(1.2mm, weak: true)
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

#let hm-figure(path, width, alt) = align(center, block(above: 2.5mm, below: 2.5mm,
  image(path, width: width, alt: alt)))

#let hm-placeholder(width, height) = align(center, block(above: 2.5mm, below: 2.5mm,
  width: width, height: height, stroke: (paint: hm-muted, thickness: 0.5pt, dash: "dashed")))

// Solutions sheet pieces.
#let hm-source(label) = text(size: 8.5pt, fill: hm-muted, label)
#let hm-statement(body) = block(width: 100%, inset: (left: 3mm), stroke: (left: 0.6pt + hm-muted),
  text(size: 10pt, body))
#let hm-solution-label() = text(size: 10pt, weight: "bold")[Megoldás:]
#let hm-no-solution() = text(fill: hm-muted, style: "italic")[Ehhez a feladathoz még nincs megoldás.]
