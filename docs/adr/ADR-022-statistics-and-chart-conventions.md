# ADR-022 — Statistics module and chart conventions

Status: Accepted (2026-12-08), with one item to confirm before Phase 1 ships (§1). Part of ADR-021 (figure engine
v2), Track A.1 of the expansion plan.

## Context

Charts (bar, grouped bar, histogram, pie, line, scatter, box plot) are the figure type with the highest exam value in
the corpus, and they come with numbers the text quotes: frequencies, percentages, mean, median, quartiles, standard
deviation. If the chart, the problem text, the solution and an AI variant compute these in different places, they
will eventually disagree. The Hungarian school convention for some statistics (quartiles, standard deviation) also
differs from common library defaults (e.g. linear-interpolated percentiles, sample standard deviation).

## Decision

### 1. One statistics module: `hm_math_core::stats`
Pure functions on a data list, exact (`BigRational`) where the values are rational, `f64` only for square roots:
`mean`, `median`, `modes` (all modes; none when every value occurs equally often), `quartiles`, `range`, `iqr`
("félterjedelem"), `population_sd` ("szórás"), `frequency_table`, `relative_frequencies`. The chart renderer, the
verifier checks (`verify::checks`), the AI consistency checker and later the answer-key tables all call this module.

**Quartiles — school (half-median) method.** Sort the data. Q2 is the median. Q1 is the median of the lower half and
Q3 the median of the upper half; for an odd count the median itself belongs to **neither** half. No interpolation
between positions other than the usual average of the two middle values. This is the method taught in Hungarian
secondary schools and the one we expect in the érettségi scoring guides.

*To confirm before Phase 1 ships:* the corpus defines quartiles only verbally ("az a szám, amelynél az adatok
(körülbelül) 25%-a kisebb") and its one numeric item (2024 minta, 9.: 1, 1, 2, 2, 3, 3, 3, 5 → Q1 = 1,5, Q3 = 3) has
an even count, where the common methods agree. The `stats` test suite must include at least three odd-count items
with their official answers from published scoring guides (javítási-értékelési útmutató). If an official guide uses a
different method, this ADR is amended before any chart or checker relies on quartiles.

**Standard deviation** is the population form (divide by n), as in the Hungarian curriculum. A sample form is not
offered in the UI.

### 2. Rounding and number format
Values are stored exactly; rounding happens only for display, with the precision the problem states (default 2
decimals) and Hungarian formatting through the shared normalizer (`3{,}5`, thousands with a thin space). Percentages
on pie charts are rounded so that displayed sectors still read as the stated data; when rounded percentages do not
sum to 100 %, the labels stay honest (no fudging), and the checker compares unrounded values.

### 3. Chart drawing conventions
- **Bars** start at 0 on a value axis with a "nice" step (1, 2, 2,5, 5 × 10ⁿ). A non-zero baseline is allowed only
  for line and scatter charts, and then the axis shows a break mark.
- **Histogram** bars touch; class bounds are printed on the axis; classes are `[a; b[` and this is stated in alt text.
- **Pie** sectors run clockwise from 12 o'clock in data order. Labels show percent, central angle (`72°`), value or
  nothing; small sectors (< 12°) get the label outside with a leader line. The data must be non-negative with a
  positive sum (`invalid_data` otherwise).
- **Box plot** uses the five-number summary from §1 (or values given directly), whiskers to minimum and maximum (no
  outlier rule in középszint), on a scaled axis that is always printed.
- **Series fills** use the B&W palette of ADR-021 in order: diagonal, cross, horizontal hatch, dotted, solid black,
  white. At most 3 series. Line charts distinguish series by dash pattern and marker shape (●, ○, ■), never colour.
- Axis titles and category names are rich labels (ADR-021 §4); category labels that do not fit are rotated 45°,
  never truncated.

### 4. Limits (validated)
≤ 30 categories, ≤ 3 series, ≤ 500 raw values (box plot, histogram), ≤ 12 pie sectors, ≤ 60 scatter points.

## Options considered

| Option | For | Against |
|---|---|---|
| **Own `stats` module with the school convention** (chosen) | one source of truth; matches what students are graded on | we maintain it (small) |
| A statistics crate (e.g. `statrs`) | less code | interpolated quantiles and sample SD by default; `f64` only; still needs the school method on top |
| Compute in the frontend for the chart form | instant feedback | a second implementation that can disagree with the verifier |

## Consequences
- A chart, its problem text and its solution can be checked against each other deterministically; AI variants of
  chart tasks become "dynamic" only through this module (ADR-021 §8).
- The quartile convention is a single function; amending it (if a scoring guide disagrees) changes every consumer at
  once and is caught by the official-answer tests.

## Notes

### Quartile check against official scoring guides (2026-12-09)
The "to confirm" item of §1 was checked against the published középszint and emelt szint papers and scoring guides of
2024 May, 2024 October, 2025 May, 2025 October and 2026 May (the first NAT 2020 exam years). The oktatas.hu and
educatio.hu servers refuse connections from the build environment, so copies on matektanarok.hu, cdn.penzcentrum.hu
and mateking.hu were used. Every item that asks for quartiles computed from raw data matches the half-median method,
and each is now a test (`stats::tests::quartiles_match_the_official_scoring_guides`):

| Paper | Data | Official min; Q1; median; Q3; max |
|---|---|---|
| 2025 May, középszint, 8. | 14 flat prices (million Ft) | 50; 55; 75; 110; 145 |
| 2025 October, középszint, 15. a) | 14 heights (cm) | 153; 162; 168; 174; 177 |
| 2024 October, középszint, 17. d) | 32 scores from a frequency table | 0; 3; 4; 6; 7 |

These rule out the interpolating methods: for the 2025 May data, Excel's QUARTILE.INC gives Q3 = 105 and
QUARTILE.EXC gives 111,25. All three items have an even count, however. The other quartile items in these papers
either read the values off a finished box plot (2026 May, 6.) or state them (2025 May emelt, 4. c)). So the
odd-count rule (the median belongs to neither half) is still not confirmed by an official answer. It stays as
decided in §1, the method Hungarian textbooks teach. When a scoring guide with an odd-count quartile item appears,
add it to the test, and amend this ADR if it disagrees.
