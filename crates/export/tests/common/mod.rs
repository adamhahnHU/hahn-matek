//! Shared export fixture: a Hungarian témazáró covering the ADR-008 "tricky Hungarian math matrix".
//!
//! Used by `tests/export_gates.rs` (gates 5–6, through the public API) and by the crate's unit tests
//! (`src/tests.rs`, via `#[path]`). ADR-014 wants gates 5–6 to eventually export the seed-derived exam from
//! `hm-store`; when the seed lands, replace the body of [`fixture_exam`] with a builder that copies the matrix
//! problems from the seed bank — every other helper here (formula list, assets, variants) stays as is.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use hm_diagrams::{DiagramSpec, TriangleSpec, TriangleTemplate};
use hm_store::model::{
    AnswerBlock, AnswerSpace, DocType, Figure, GuidePart, GuideRow, GuideSolution, HeaderFlags, ItemMeta,
    LayoutOptions, ScoringGuide, SheetGroup, SheetItem, SolutionOrigin, Szint, TemakorFo, Worksheet,
    WorksheetDoc,
};
use serde_json::{Value, json};

pub mod pdf_text;

/// Hungarian text with every long double-accent letter.
pub const HU_SAMPLE: &str = "Győző tűzőgépe; ŐRZŐ, ŰRHAJÓ";

/// Path of the raster figure inside the test asset source.
pub const RASTER_PATH: &str = "test/oszlopdiagram.png";

/// One formula of the matrix: canonical LaTeX and the Typst markup verified to render it correctly (tight decimal
/// comma `3","5`, `arrow(A B)`, `op("tg")`, units as `10" cm"`). The Typst column is the contract for
/// `hm_math_core::to_typst`; unit tests in this crate use it while math-core is being written.
pub struct Formula {
    pub latex: &'static str,
    pub display: bool,
    pub typst: &'static str,
}

const fn f(latex: &'static str, typst: &'static str) -> Formula {
    Formula {
        latex,
        display: false,
        typst,
    }
}

const fn d(latex: &'static str, typst: &'static str) -> Formula {
    Formula {
        latex,
        display: true,
        typst,
    }
}

// Group A formulas, in document order.
pub const A1_A: Formula = f("a = 3{,}5", r#"a = 3","5"#);
pub const A1_B: Formula = f("b = -0{,}25", r#"b = -0","25"#);
pub const A1_EXPR: Formula = d(r"\frac{a+b}{2} \cdot \sqrt{16}", "(a+b)/2 dot sqrt(16)");
pub const A2_ROOT: Formula = f(r"\sqrt[3]{x} = 2", "root(3, x) = 2");
pub const A2_QUAD: Formula = f("x^2 - 5x + 6 = 0", "x^2 - 5x + 6 = 0");
pub const A3_TG: Formula = f(
    r"\operatorname{tg} 30^\circ \cdot \operatorname{ctg} 30^\circ",
    r#"op("tg") 30 degree dot op("ctg") 30 degree"#,
);
pub const A3_PYTH: Formula = f(
    r"\sin^2 \alpha + \cos^2 \alpha = 1",
    "sin^2 alpha + cos^2 alpha = 1",
);
pub const A3_ANGLES: Formula = f(
    r"\alpha + \beta + \gamma = 180^\circ",
    "alpha + beta + gamma = 180 degree",
);
pub const A4_POINT: Formula = f("P(2{,}5; -1)", r#"P(2","5; -1)"#);
pub const A4_VEC: Formula = f(r"\vec{v}", "arrow(v)");
pub const A4_AB: Formula = f(r"\overrightarrow{AB}", "arrow(A B)");
pub const A4_CM: Formula = f(r"10\text{ cm}", r#"10" cm""#);
pub const A5_CASES: Formula = d(
    r"\begin{cases} 2x + y = 7 \\ x - y = -1 \end{cases}",
    "cases(2x + y = 7, x - y = -1)",
);
pub const A5_R: Formula = f(r"x, y \in \mathbb{R}", "x, y in RR");
pub const A6_CLOSED: Formula = f("[1; 4]", "[1; 4]");
pub const A6_OPEN: Formula = f("]a; b[", r"\]a; b\[");
pub const A6_PI: Formula = f(r"\pi \approx 3{,}14", r#"pi approx 3","14"#);

/// Every formula of group A (each appears exactly once in the student sheet).
pub const GROUP_A_FORMULAS: [&Formula; 17] = [
    &A1_A, &A1_B, &A1_EXPR, &A2_ROOT, &A2_QUAD, &A3_TG, &A3_PYTH, &A3_ANGLES, &A4_POINT, &A4_VEC, &A4_AB,
    &A4_CM, &A5_R, &A5_CASES, &A6_CLOSED, &A6_OPEN, &A6_PI,
];

// Group B and solutions.
pub const B1_A: Formula = f("a = 4{,}5", r#"a = 4","5"#);
pub const B1_EXPR: Formula = d(r"\frac{a-1}{2} \cdot \sqrt{9}", "(a-1)/2 dot sqrt(9)");
pub const B2_ROOT: Formula = f(r"\sqrt[3]{x} = 3", "root(3, x) = 3");
pub const S1: Formula = d(
    r"\frac{3{,}5 - 0{,}25}{2} \cdot 4 = 6{,}5",
    r#"(3","5 - 0","25)/2 dot 4 = 6","5"#,
);
pub const S2A: Formula = f("x = 8", "x = 8");
pub const S2B: Formula = f("x_1 = 2,\\ x_2 = 3", r#"x_1 = 2 \, space x_2 = 3"#);
pub const S3: Formula = f(
    r"\operatorname{tg} 30^\circ \cdot \operatorname{ctg} 30^\circ = 1",
    r#"op("tg") 30 degree dot op("ctg") 30 degree = 1"#,
);
pub const S5: Formula = f("x = 2,\\ y = 3", r#"x = 2 \, space y = 3"#);

/// All formulas the fixture uses anywhere (for the unit-test `to_typst` lookup).
pub fn all_formulas() -> Vec<&'static Formula> {
    let mut v: Vec<&'static Formula> = GROUP_A_FORMULAS.to_vec();
    v.extend([&B1_A, &B1_EXPR, &B2_ROOT, &S1, &S2A, &S2B, &S3, &S5]);
    v
}

// ------------------------------------------------------------------ Tiptap JSON builders

pub fn t(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

pub fn b(text: &str) -> Value {
    json!({"type": "text", "text": text, "marks": [{"type": "bold"}]})
}

pub fn i(text: &str) -> Value {
    json!({"type": "text", "text": text, "marks": [{"type": "italic"}]})
}

pub fn m(formula: &Formula) -> Value {
    json!({"type": "mathInline", "attrs": {"latex": formula.latex}})
}

pub fn p(content: Vec<Value>) -> Value {
    json!({"type": "paragraph", "content": content})
}

pub fn display(formula: &Formula) -> Value {
    json!({"type": "mathDisplay", "attrs": {"latex": formula.latex}})
}

pub fn sub_parts(items: Vec<Vec<Value>>) -> Value {
    let items: Vec<Value> = items
        .into_iter()
        .map(|blocks| json!({"type": "listItem", "content": blocks}))
        .collect();
    json!({"type": "orderedList", "attrs": {"start": 1, "type": "a"}, "content": items})
}

pub fn figure(id: &str, width_mm: Option<f64>) -> Value {
    match width_mm {
        Some(w) => json!({"type": "figure", "attrs": {"ref": id, "widthMm": w}}),
        None => json!({"type": "figure", "attrs": {"ref": id}}),
    }
}

pub fn doc(blocks: Vec<Value>) -> Value {
    json!({"type": "doc", "content": blocks})
}

fn meta(temakor_fo: TemakorFo, source_label: Option<&str>) -> ItemMeta {
    ItemMeta {
        evfolyam: 10,
        szint: Szint::Kozepszint,
        temakor_fo,
        temakor_al: None,
        nehezseg: 3,
        source_label: source_label.map(str::to_string),
    }
}

fn item(
    id: &str,
    points: u32,
    content: Value,
    solution: Option<Value>,
    diagrams: Vec<Figure>,
    meta: ItemMeta,
) -> SheetItem {
    SheetItem {
        answers: None,
        id: id.to_string(),
        origin_problem_id: None,
        points: Some(points),
        content_doc: content,
        solution_doc: solution,
        diagrams,
        meta,
        pair_id: None,
        verification: None,
        scoring_guide: None,
        solution_origin: None,
        unreadable_answers: None,
    }
}

pub fn triangle_spec() -> DiagramSpec {
    DiagramSpec::Triangle(TriangleSpec {
        template: TriangleTemplate::Right,
        sides: [6.0, 8.0, 10.0],
        vertex_labels: ["A".into(), "B".into(), "C".into()],
        side_labels: ["a = 6 cm".into(), "b = 8 cm".into(), "c".into()],
        angle_labels: ["α".into(), "β".into(), String::new()],
        angle_arcs: [true, true, false],
        right_angle_mark: true,
        altitude: None,
        median: None,
        bisector: None,
        circumcircle: false,
        incircle: false,
        blank_labels: None,
    })
}

// ------------------------------------------------------------------ the exam

/// The fixture témazáró (group A: 6 tasks, group B: 3 tasks, solutions for tasks 1–5 of group A).
pub fn fixture_exam() -> Worksheet {
    let a1 = item(
        "a1",
        5,
        doc(vec![
            p(vec![b(HU_SAMPLE), t(".")]),
            p(vec![
                t("Számítsd ki a kifejezés pontos értékét, ha "),
                m(&A1_A),
                t(" és "),
                m(&A1_B),
                t("!"),
            ]),
            display(&A1_EXPR),
        ]),
        Some(doc(vec![p(vec![t("Behelyettesítve:")]), display(&S1)])),
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, Some("Sokszínű 10. • 145/8")),
    );
    let a2 = item(
        "a2",
        6,
        doc(vec![
            p(vec![t(
                "Oldd meg az alábbi egyenleteket a valós számok halmazán!",
            )]),
            sub_parts(vec![vec![p(vec![m(&A2_ROOT)])], vec![p(vec![m(&A2_QUAD)])]]),
        ]),
        Some(doc(vec![sub_parts(vec![
            vec![p(vec![m(&S2A)])],
            vec![p(vec![t("A gyöktényezős alakból "), m(&S2B), t(".")])],
        ])])),
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, None),
    );
    let a3 = item(
        "a3",
        4,
        doc(vec![
            p(vec![t("Számítsd ki a "), m(&A3_TG), t(" szorzat értékét!")]),
            p(vec![
                t("Igazold, hogy "),
                m(&A3_PYTH),
                t(", és hogy egy háromszögben "),
                m(&A3_ANGLES),
                t(". "),
                i("Ő és Ű is számít."),
            ]),
        ]),
        Some(doc(vec![p(vec![
            m(&S3),
            t(", mert a két érték egymás reciproka."),
        ])])),
        vec![],
        meta(TemakorFo::Geometria, Some("Érettségi 2011. május • II/13")),
    );
    let a4 = item(
        "a4",
        7,
        doc(vec![
            p(vec![
                t("Adott a "),
                m(&A4_POINT),
                t(" pont, a "),
                m(&A4_VEC),
                t(" vektor és az "),
                m(&A4_AB),
                t(" vektor. A háromszög átfogója "),
                m(&A4_CM),
                t(" hosszú (lásd az ábrát)."),
            ]),
            figure("fig-haromszog", Some(60.0)),
            p(vec![t("Számítsd ki a háromszög hegyesszögeit!")]),
        ]),
        Some(doc(vec![p(vec![t(
            "Pitagorasz-tétellel, majd szögfüggvényekkel.",
        )])])),
        vec![Figure::Parametric {
            id: "fig-haromszog".into(),
            spec: triangle_spec(),
            width_mm: Some(70.0),
        }],
        meta(TemakorFo::Geometria, None),
    );
    let a5 = item(
        "a5",
        8,
        doc(vec![
            p(vec![t("Oldd meg az egyenletrendszert, ahol "), m(&A5_R), t("!")]),
            display(&A5_CASES),
        ]),
        Some(doc(vec![p(vec![
            t("A két egyenletet összeadva "),
            m(&S5),
            t("."),
        ])])),
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, None),
    );
    let a6 = item(
        "a6",
        10,
        doc(vec![
            p(vec![
                t("Az oszlopdiagram egy osztály jegyeit mutatja. Add meg a "),
                m(&A6_CLOSED),
                t(" zárt és a "),
                m(&A6_OPEN),
                t(" nyílt intervallum közös részét, ha "),
                m(&A6_PI),
                t("."),
            ]),
            figure("fig-diagram", None),
        ]),
        None, // no solution yet → "Ehhez a feladathoz még nincs megoldás."
        vec![Figure::Asset {
            id: "fig-diagram".into(),
            path: RASTER_PATH.into(),
            mime: "image/png".into(),
            alt_hu: Some("Oszlopdiagram a jegyekről".into()),
            width_mm: Some(32.0),
        }],
        meta(TemakorFo::ValoszinusegStatisztika, None),
    );

    let mut b1 = item(
        "b1",
        5,
        doc(vec![
            p(vec![b(HU_SAMPLE), t(".")]),
            p(vec![t("Számítsd ki a kifejezés értékét, ha "), m(&B1_A), t("!")]),
            display(&B1_EXPR),
        ]),
        None,
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, None),
    );
    b1.pair_id = Some("a1".into());
    let mut b2 = item(
        "b2",
        6,
        doc(vec![
            p(vec![t("Oldd meg a valós számok halmazán!")]),
            sub_parts(vec![vec![p(vec![m(&B2_ROOT)])], vec![p(vec![m(&A2_QUAD)])]]),
        ]),
        None,
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, None),
    );
    b2.pair_id = Some("a2".into());
    let mut b4 = a4.clone();
    b4.id = "b4".into();
    b4.pair_id = Some("a4".into());

    Worksheet {
        id: Some(7),
        uuid: "0193a5c4-7c1e-7d2a-9b1e-5f2a3c4d5e6f".into(),
        title: "10.B – Másodfokú egyenletek és geometria TZ".into(),
        doc_type: DocType::Temazaro,
        doc: WorksheetDoc {
            groups: vec![
                SheetGroup {
                    id: "g-a".into(),
                    items: vec![a1, a2, a3, a4, a5, a6],
                    generated_from: None,
                },
                SheetGroup {
                    id: "g-b".into(),
                    items: vec![b1, b2, b4],
                    generated_from: Some("g-a".into()),
                },
            ],
            header_layout: None,
            // No answer space: the gate fixture must fit on one page (answer spaces have their own tests).
            default_answer: Some(AnswerSpace::None),
            subtitle: "Második témazáró dolgozat".into(),
            date: String::new(),
            header: HeaderFlags::default(),
            layout: LayoutOptions::default(),
            grading_footer: false,
        },
        is_draft: false,
        updated_at: None,
    }
}

/// The same exam as a "Gyakorló feladatsor" with dotted answer lines and two columns.
pub fn fixture_gyakorlo() -> Worksheet {
    let mut ws = fixture_exam();
    ws.doc_type = DocType::Gyakorlo;
    ws.title = "Gyakorló feladatsor – másodfokú egyenletek".into();
    ws.doc.subtitle = "Ismétlés a témazáró előtt".into();
    ws.doc.date = "2026. december 3.".into();
    ws.doc.layout = LayoutOptions { two_columns: true };
    ws.doc.default_answer = Some(AnswerSpace::Lines { count: 4 });
    ws
}

// ------------------------------------------------------------------ assets

/// A small, deterministic bar-chart PNG (240 × 160 px).
pub fn raster_png() -> Vec<u8> {
    use resvg::tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
    let mut pm = Pixmap::new(240, 160).unwrap();
    pm.fill(Color::WHITE);
    let mut paint = Paint::default();
    paint.set_color(Color::BLACK);
    for (k, h) in [40.0f32, 90.0, 130.0, 70.0, 30.0].iter().enumerate() {
        let x = 20.0 + k as f32 * 42.0;
        let rect = Rect::from_xywh(x, 150.0 - h, 28.0, *h).unwrap();
        pm.fill_rect(rect, &paint, Transform::identity(), None);
    }
    pm.encode_png().unwrap()
}

/// Asset source serving the fixture's raster figure.
pub struct FixtureAssets {
    files: HashMap<String, Vec<u8>>,
}

impl FixtureAssets {
    pub fn new() -> Self {
        let mut files = HashMap::new();
        files.insert(RASTER_PATH.to_string(), raster_png());
        Self { files }
    }
}

impl hm_export::AssetSource for FixtureAssets {
    fn read(&self, rel_path: &str) -> Option<Vec<u8>> {
        self.files.get(rel_path).cloned()
    }
}

// ------------------------------------------------------------------ Érettségi with the official guide (ADR-020)

fn guide_row(
    content: &str,
    points: u32,
    points_text: &str,
    note: Option<&str>,
    unit_break: bool,
) -> GuideRow {
    GuideRow {
        content_md: content.into(),
        points: Some(points),
        points_text: points_text.into(),
        note_md: note.map(str::to_string),
        unit_break,
    }
}

/// Two Érettségi tasks carrying the official scoring guide: a single-table part I task with a figure in a cell, and
/// a part II task with sub-parts, two alternative solutions, a gondolati egység break, notes and remarks.
pub fn fixture_erettsegi() -> Worksheet {
    let mut t9 = item(
        "e9",
        3,
        hm_math_core::doc::from_markdown_math(
            "Egy háromszög egyik oldala 6 cm hosszú, az oldalon fekvő két szög $45^\\circ$-os, illetve $70^\\circ$-os. Határozza meg a $45^\\circ$-os szöggel szemközti oldal hosszát! Válaszát indokolja!",
        )
        .doc,
        None,
        vec![Figure::Asset {
            id: "ut-9-gfig1".into(),
            path: RASTER_PATH.into(),
            mime: "image/png".into(),
            alt_hu: Some("háromszög".into()),
            width_mm: Some(30.0),
        }],
        meta(TemakorFo::Geometria, Some("Érettségi 2026. május • I/9")),
    );
    t9.scoring_guide = Some(ScoringGuide {
        parts: vec![GuidePart {
            label: None,
            total_points: 3,
            solutions: vec![GuideSolution {
                title: None,
                rows: vec![
                    guide_row(
                        "A harmadik szög $(180 - 45 - 70 =)\\ 65^\\circ$-os.",
                        1,
                        "1 pont",
                        None,
                        false,
                    ),
                    guide_row(
                        "A keresett oldal hosszát jelölje $b$. Szinusztétellel: $\\frac{b}{6} = \\frac{\\sin 45^\\circ}{\\sin 65^\\circ}$\n\n![háromszög](asset:ut-9-gfig1)",
                        1,
                        "1 pont",
                        None,
                        false,
                    ),
                    guide_row("ahonnan $b \\approx 4{,}68$ (cm).", 1, "1 pont", None, false),
                ],
                remarks_md: vec![],
            }],
        }],
        notes_md: vec![],
    });
    t9.solution_origin = Some(SolutionOrigin::Official);
    let mut t13 = item(
        "e13",
        11,
        hm_math_core::doc::from_markdown_math(
            "a) Oldja meg az alábbi egyenletet a valós számok halmazán!\n\n$$(x+3)^2 + 2(x+3) = 80$$\n\nb) Két pozitív szám összege 15. Ha a kisebb szám háromszorosához hozzáadjuk a nagyobb szám kétszeresét, akkor ugyanazt az értéket kapjuk, mintha a nagyobb szám háromszorosából kivonjuk a kisebb szám kétszeresét. Határozza meg ezt a két számot!",
        )
        .doc,
        None,
        vec![],
        meta(TemakorFo::SzamelmeletAlgebra, Some("Érettségi 2026. május • II/A/13")),
    );
    let sol = |title: Option<&str>, rows: Vec<GuideRow>, remarks: Vec<&str>| GuideSolution {
        title: title.map(str::to_string),
        rows,
        remarks_md: remarks.into_iter().map(str::to_string).collect(),
    };
    t13.scoring_guide = Some(ScoringGuide {
        parts: vec![
            GuidePart {
                label: Some("a)".into()),
                total_points: 5,
                solutions: vec![
                    sol(
                        Some("első megoldás"),
                        vec![
                            guide_row(
                                "Elvégezve a négyzetre emelést: $x^2 + 6x + 9 + 2(x+3) = 80$.",
                                1,
                                "1 pont",
                                None,
                                false,
                            ),
                            guide_row("Nullára rendezve: $x^2 + 8x - 65 = 0$.", 1, "1 pont", None, false),
                            guide_row("$x = 5$ vagy $x = -13$.", 2, "2 pont", None, false),
                            guide_row(
                                "Ellenőrzés behelyettesítéssel vagy ekvivalens átalakításokra hivatkozással.",
                                1,
                                "1 pont",
                                None,
                                true,
                            ),
                        ],
                        vec![],
                    ),
                    sol(
                        Some("második megoldás"),
                        vec![
                            guide_row(
                                "Vezessük be az $a = x + 3$ új ismeretlent.",
                                1,
                                "1 pont",
                                None,
                                false,
                            ),
                            guide_row(
                                "Ezzel az egyenlet $a^2 + 2a - 80 = 0$ alakba írható.",
                                1,
                                "1 pont",
                                None,
                                false,
                            ),
                            guide_row("$a = 8$ vagy $a = -10$", 1, "1 pont", None, false),
                            guide_row(
                                "$x = 5$, illetve $x = -13$.",
                                1,
                                "1 pont",
                                Some(
                                    "Ez a pont akkor is jár, ha a vizsgázó csak az egyik gyököt adja meg helyesen.",
                                ),
                                false,
                            ),
                            guide_row("Ellenőrzés.", 1, "1 pont", None, true),
                        ],
                        vec![
                            "Ha a vizsgázó a megoldóképlet nélkül, szorzattá alakítással oldja meg az egyenletet, teljes pontszámot kapjon.",
                        ],
                    ),
                ],
            },
            GuidePart {
                label: Some("b)".into()),
                total_points: 6,
                solutions: vec![sol(
                    None,
                    vec![
                        guide_row(
                            "Legyen a kisebb szám $a$ $(0 < a < 7{,}5)$, a nagyobb szám $15 - a$.",
                            1,
                            "1 pont",
                            None,
                            false,
                        ),
                        guide_row(
                            "Megoldandó az alábbi egyenlet: $3a + 2(15 - a) = 3(15 - a) - 2a$.",
                            2,
                            "2 pont",
                            None,
                            false,
                        ),
                        guide_row(
                            "$a = 2{,}5$, a nagyobb szám $12{,}5$.",
                            2,
                            "1-1 pont",
                            None,
                            false,
                        ),
                        guide_row("Ellenőrzés a szöveg alapján.", 1, "1 pont", None, true),
                    ],
                    vec![],
                )],
            },
        ],
        notes_md: vec![],
    });
    t13.solution_origin = Some(SolutionOrigin::Official);
    let mut ws = fixture_exam();
    ws.title = "Érettségi 2026. május – válogatás".into();
    ws.doc.groups = vec![SheetGroup {
        id: "erettsegi".into(),
        items: vec![t9, t13],
        generated_from: None,
    }];
    ws
}

// ------------------------------------------------------------------ answer spaces per sub-part (ADR-019)

/// Inline math from a LaTeX string (fixtures that are rendered with the real engines only).
pub fn ml(latex: &str) -> Value {
    json!({"type": "mathInline", "attrs": {"latex": latex}})
}

fn block(part: Option<u8>, space: AnswerSpace) -> AnswerBlock {
    AnswerBlock { part, space }
}

/// A témazáró whose tasks need different room per sub-part: a function task with a) coordinate system, b) lines,
/// c) a boxed short answer with unit; a geometry task with two short answers and a grid at the end; a value table
/// without sub-parts; a task whose configured part no longer exists (falls back to the end).
pub fn fixture_answer_parts(two_columns: bool) -> Worksheet {
    let f1 = {
        let mut it = item(
            "p1",
            8,
            doc(vec![
                p(vec![
                    t("Adott az "),
                    ml("f(x) = x^2 - 2x - 3"),
                    t(" "),
                    ml("(x \\in \\mathbb{R})"),
                    t(" függvény."),
                ]),
                sub_parts(vec![
                    vec![p(vec![
                        t("Ábrázold a függvényt a "),
                        ml("[-2; 4]"),
                        t(" intervallumon!"),
                    ])],
                    vec![p(vec![t("Határozd meg a függvény zérushelyeit!")])],
                    vec![p(vec![t(
                        "A zérushelyek és a grafikon csúcspontja egy háromszöget határoznak meg. \
                         Mekkora a területe? (1 egység = 1 cm)",
                    )])],
                ]),
            ]),
            None,
            vec![],
            meta(TemakorFo::FuggvenyekAnalizis, None),
        );
        it.answers = Some(vec![
            block(
                Some(0),
                AnswerSpace::Coordinate {
                    x_min: -3,
                    x_max: 5,
                    y_min: -5,
                    y_max: 4,
                },
            ),
            block(Some(1), AnswerSpace::Lines { count: 3 }),
            block(
                Some(2),
                AnswerSpace::ShortAnswer {
                    unit: Some("cm²".into()),
                    label: Some("T =".into()),
                    boxed: true,
                },
            ),
        ]);
        it
    };
    let f2 = {
        let mut it = item(
            "p2",
            5,
            doc(vec![
                p(vec![t(
                    "Egy derékszögű háromszög egyik befogója 6 cm, az átfogója 10 cm hosszú.",
                )]),
                sub_parts(vec![
                    vec![p(vec![t("Milyen hosszú a másik befogó?")])],
                    vec![p(vec![t("Mekkora a háromszög legkisebb szöge?")])],
                ]),
                p(vec![t("Készíts vázlatot!")]),
            ]),
            None,
            vec![],
            meta(TemakorFo::Geometria, None),
        );
        it.answers = Some(vec![
            block(
                Some(0),
                AnswerSpace::ShortAnswer {
                    unit: Some("cm".into()),
                    label: Some("A másik befogó hossza:".into()),
                    boxed: false,
                },
            ),
            block(
                Some(1),
                AnswerSpace::ShortAnswer {
                    unit: Some("°".into()),
                    label: None,
                    boxed: true,
                },
            ),
            block(None, AnswerSpace::Grid { height_mm: 35 }),
        ]);
        it
    };
    let f3 = {
        let mut it = item(
            "p3",
            3,
            doc(vec![p(vec![
                t("Töltsd ki az értéktáblázatot a "),
                ml("g(x) = 2x - 1"),
                t(" függvényhez!"),
            ])]),
            None,
            vec![],
            meta(TemakorFo::FuggvenyekAnalizis, None),
        );
        it.set_single_answer(Some(AnswerSpace::ValueTable {
            header: "x".into(),
            values: vec![
                "-2".into(),
                "-1".into(),
                "0".into(),
                "\\frac{1}{2}".into(),
                "1".into(),
                "2".into(),
            ],
            row_label: "g(x)".into(),
        }));
        it
    };
    let f4 = {
        // Part `c)` was deleted from the text: its space must print at the end, before the end slot.
        let mut it = item(
            "p4",
            4,
            doc(vec![
                p(vec![t("Oldd meg az egyenleteket!")]),
                sub_parts(vec![
                    vec![p(vec![ml("3x + 4 = 19")])],
                    vec![p(vec![ml("x^2 = 49")])],
                ]),
            ]),
            None,
            vec![],
            meta(TemakorFo::SzamelmeletAlgebra, None),
        );
        it.answers = Some(vec![
            block(Some(0), AnswerSpace::Lines { count: 2 }),
            block(Some(1), AnswerSpace::Lines { count: 2 }),
            block(Some(2), AnswerSpace::Blank { height_mm: 15 }),
            block(
                None,
                AnswerSpace::ShortAnswer {
                    unit: None,
                    label: None,
                    boxed: false,
                },
            ),
        ]);
        it
    };
    let mut ws = fixture_exam();
    ws.title = "11.A – Függvények és geometria".into();
    ws.doc.subtitle = "Témazáró dolgozat".into();
    ws.doc.groups.truncate(1);
    ws.doc.groups[0].items = vec![f1, f2, f3, f4];
    ws.doc.layout = LayoutOptions { two_columns };
    ws.doc.default_answer = Some(AnswerSpace::Lines { count: 4 });
    ws
}
