//! Parametric diagram descriptors (SPEC §5.4 pathway 3, ADR-015 contract).
//!
//! A [`DiagramSpec`] is what gets stored next to a problem (inside `Figure::Parametric`) and what the Diagram Studio
//! form edits. Rendering is a pure function of the spec, so re-opening a diagram restores every parameter.
//!
//! Text fields (`label`, vertex/side/angle names …) are plain Unicode typed by the teacher. Rendering rules:
//! `_` followed by a run of letters/digits (or `_{…}`) renders that run as a subscript (`m_a` → m with subscript a,
//! `x_1 = 2`); `^` / `^{…}` likewise renders a superscript. Single letters render italic (variables), words (`cm`,
//! `sin`) upright. Numbers produced by the renderer itself always use the Hungarian decimal comma (`2,5`) and `−`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One parametric diagram (tagged by `kind`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum DiagramSpec {
    /// A. Koordináta-rendszer és függvényábrázolás
    Coordinate(CoordinateSpec),
    /// B. Háromszögek és euklideszi geometria
    Triangle(TriangleSpec),
    /// C. Négyszögek és térbeli testek
    Shape(ShapeSpec),
    /// D. Halmazábrák (Venn-diagramok)
    Venn(VennSpec),
    /// E. Számegyenes és intervallumok
    NumberLine(NumberLineSpec),
    /// F. Statisztikai diagramok (ADR-022)
    Chart(ChartSpec),
    /// G. Gráfok (gráfelmélet)
    Graph(GraphSpec),
    /// H. Szabad geometriai szerkesztés (ADR-023)
    Geometry(GeometrySpec),
    /// I. Valószínűségi fa (ADR-021 Notes A.8)
    Tree(TreeSpec),
}

// ---------------------------------------------------------------- A. coordinate system

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordinateSpec {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    /// Light grid lines at every integer.
    pub grid: bool,
    /// Integer tick labels on both axes.
    pub tick_labels: bool,
    /// 0–6 functions.
    pub functions: Vec<FunctionPlot>,
    /// Extra marked points (teacher-defined).
    pub points: Vec<MarkedPoint>,
    /// Automatically mark roots, vertices and pairwise intersections of the plotted functions.
    pub auto_key_points: bool,
    /// Axis titles printed at the arrow tips instead of `x` / `y` (`idő (perc)`, `út (m)`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub x_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub y_title: String,
    /// Tick (and grid) step per axis, labelled at every step when there is room; automatic when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y_step: Option<f64>,
    /// Lines `a·x + b·y = c` (vertical ones included).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CoordLine>>")]
    pub lines: Vec<CoordLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CoordSegment>>")]
    pub segments: Vec<CoordSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CoordPolygon>>")]
    pub polygons: Vec<CoordPolygon>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CoordCircle>>")]
    pub circles: Vec<CoordCircle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CoordVector>>")]
    pub vectors: Vec<CoordVector>,
}

/// Line pattern of a curve or object; tells up to six graphs apart in black and white.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

/// A restricted domain; a missing end is unbounded (`[4; +∞[`). Ends use the number line's [`Endpoint`]: a filled
/// dot when `closed`, an empty one otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Domain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<Endpoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<Endpoint>,
}

/// One piece of a piecewise function.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Piece {
    pub family: FunctionFamily,
    pub domain: Domain,
}

/// Line `a·x + b·y = c`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordLine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    /// Name printed near the end of the line (`e`).
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub style: LineStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordSegment {
    pub from: [f64; 2],
    pub to: [f64; 2],
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub style: LineStyle,
    /// Dots at both ends.
    #[serde(default)]
    pub endpoints: bool,
}

/// Closed polygon (a triangle or quadrilateral on the grid), optionally hatched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordPolygon {
    pub points: Vec<[f64; 2]>,
    #[serde(default)]
    pub hatch: bool,
    /// Vertex names in point order (`A`, `B`, `C`); empty entries are not printed.
    #[serde(default)]
    pub vertex_labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordCircle {
    pub center: [f64; 2],
    pub r: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub style: LineStyle,
    /// Dot at the centre.
    #[serde(default)]
    pub show_center: bool,
}

/// Arrow from `from` (the origin when omitted) to `to`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CoordVector {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<[f64; 2]>,
    pub to: [f64; 2],
    /// Name; printed with an arrow over it (`v` → v⃗).
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FunctionPlot {
    /// Function name used in the label, e.g. `f`, `g`, `h`.
    pub name: String,
    pub family: FunctionFamily,
    /// Draw dashed (to tell functions apart in black and white).
    pub dashed: bool,
    /// Show the formula label (`f(x) = 2x − 3`) next to the curve.
    pub show_label: bool,
    /// Restricted domain with endpoint dots (`f: [4; 8[ → ℝ`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub domain: Option<Domain>,
    /// Line pattern; overrides `dashed` when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line: Option<LineStyle>,
}

/// Function templates; the teacher fills in coefficients (no formula typing, INV-01).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum FunctionFamily {
    /// `m·x + b`
    Linear { m: f64, b: f64 },
    /// `a·x² + b·x + c`
    Quadratic { a: f64, b: f64, c: f64 },
    /// `a·√(x − h) + k`
    Sqrt { a: f64, h: f64, k: f64 },
    /// `a·|x − h| + k`
    Abs { a: f64, h: f64, k: f64 },
    /// `a / (x − h) + k`
    Reciprocal { a: f64, h: f64, k: f64 },
    /// `a·sin(b·(x − c)) + d` (x in radians)
    Sin { a: f64, b: f64, c: f64, d: f64 },
    /// `a·cos(b·(x − c)) + d`
    Cos { a: f64, b: f64, c: f64, d: f64 },
    /// `a·base^(x − h) + k`
    Exp { base: f64, a: f64, h: f64, k: f64 },
    /// `a·log_base(x − h) + k`
    Log { base: f64, a: f64, h: f64, k: f64 },
    /// Szakaszonként megadott függvény: up to 6 pieces, each a non-piecewise family on its own domain.
    Piecewise { pieces: Vec<Piece> },
    /// A curve through 2–30 points with increasing x: a broken line, or a smooth monotone cubic (no fake extrema
    /// between the points) when `smooth`.
    ThroughPoints { points: Vec<[f64; 2]>, smooth: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MarkedPoint {
    pub x: f64,
    pub y: f64,
    /// e.g. `P`; empty = no name.
    pub label: String,
    /// Append `(x; y)` with Hungarian notation.
    pub show_coords: bool,
}

// ---------------------------------------------------------------- B. triangles

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TriangleTemplate {
    /// Derékszögű — right angle at C, `c` is the hypotenuse.
    Right,
    /// Általános
    General,
    /// Egyenlő szárú — `a == b` (legs), `c` is the base.
    Isosceles,
    /// Egyenlő oldalú
    Equilateral,
}

/// Vertex selector for altitude / median / bisector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Vertex {
    A,
    B,
    C,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TriangleSpec {
    pub template: TriangleTemplate,
    /// Side lengths `[a, b, c]` (a opposite A …). The template's constraints are enforced by the renderer
    /// (e.g. equilateral uses `a` for all three); invalid triangles yield `DiagramError::InvalidTriangle`.
    pub sides: [f64; 3],
    /// Vertex names, default `["A","B","C"]`; empty string hides one.
    pub vertex_labels: [String; 3],
    /// Side labels, e.g. `["a","b","c = 10 cm"]`; empty hides.
    pub side_labels: [String; 3],
    /// Angle labels at A, B, C, e.g. `["α","β","γ"]`; empty hides the label.
    pub angle_labels: [String; 3],
    /// Draw the angle arc at A, B, C.
    pub angle_arcs: [bool; 3],
    /// Hungarian right-angle mark (quarter arc with a central dot) at C for right triangles.
    pub right_angle_mark: bool,
    /// Dashed altitude from this vertex, with right-angle mark at the foot; label `m_a`/`m_b`/`m_c`.
    pub altitude: Option<Vertex>,
    pub median: Option<Vertex>,
    pub bisector: Option<Vertex>,
    pub circumcircle: bool,
    pub incircle: bool,
    /// Fill-in figure (2026-11-30): labels printed as empty boxes for students to fill in. Ids: `side_a`, `side_b`,
    /// `side_c`, `angle_a`, `angle_b`, `angle_c`, `vertex_a`, `vertex_b`, `vertex_c`. A label `c = 10 cm` keeps its
    /// name (`c =` ☐); a blank whose label is empty prints just the box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blank_labels: Option<Vec<String>>,
}

// ---------------------------------------------------------------- C. quadrilaterals & solids

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ShapeKind {
    // 2D
    Parallelogram,
    Trapezoid,
    Rhombus,
    Kite,
    Rectangle,
    // 3D (oblique/cavalier projection, hidden edges dashed)
    Cube,
    Cuboid,
    Cylinder,
    /// Négyzet alapú gúla
    Pyramid,
    Cone,
    Sphere,
    // A.6 solids (ADR-021 notes)
    /// Szabályos n oldalú hasáb: `n` (3–8), `a` alapél, `h` magasság.
    Prism,
    /// Szabályos n oldalú gúla: `n` (3–8), `a` alapél, `h` magasság.
    RegularPyramid,
    /// Szabályos tetraéder: `a` él.
    Tetrahedron,
    /// Sarokgúla: három derékszög az A csúcsnál, élei `a`, `b`, `c`.
    CornerTetrahedron,
    /// Csonka kúp: `r` alapkör, `r2` fedőkör sugara, `h` magasság.
    TruncatedCone,
    /// Négyzet alapú csonka gúla: `a` alapél, `a2` fedőél, `h` magasság.
    TruncatedPyramid,
    /// Félgömb: `r`.
    Hemisphere,
}

/// Plane section of a cube or cuboid, drawn hatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SectionKind {
    /// Átlós metszet: a két szemközti függőleges élen át (téglalap).
    Diagonal,
    /// Az egyik csúcsból induló három él felezőpontján átmenő metszet (háromszög).
    Midpoints,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Dimensions are used per shape: rectangle `a,b`; parallelogram `a,b,angle_deg`; trapezoid `a` (long base),
/// `c` (short base), `h`; rhombus `a, angle_deg`; kite `d1 = a`, `d2 = b`; cube `a`; cuboid `a,b,c`;
/// cylinder/cone `r,h`; pyramid `a,h`; sphere `r`. Unused fields are ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShapeSpec {
    pub shape: ShapeKind,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub h: f64,
    pub r: f64,
    pub angle_deg: f64,
    /// Dimension labels keyed by `a`, `b`, `c`, `m` (height), `r`, `s` (slant/edge), `d` (diagonal).
    /// Missing/empty key = not drawn.
    pub labels: BTreeMap<String, String>,
    /// Name vertices A, B, C, D (E, F, G, H for solids).
    pub vertex_labels: bool,
    /// Draw the (dashed) height segment `m`.
    pub show_height: bool,
    /// Draw the radius segment `r` (cylinder, cone, sphere).
    pub show_radius: bool,
    /// Number of base sides of a prism or regular pyramid (3–8); 0 = 3.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    #[ts(optional, as = "Option<u8>")]
    pub n: u8,
    /// Top edge of a truncated pyramid (must be shorter than `a`).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    #[ts(optional, as = "Option<f64>")]
    pub a2: f64,
    /// Top radius of a truncated cone (must be shorter than `r`).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    #[ts(optional, as = "Option<f64>")]
    pub r2: f64,
    /// Draw the space diagonal of a cube or cuboid (label key `d`).
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(optional, as = "Option<bool>")]
    pub space_diagonal: bool,
    /// Draw the diagonal of the base face of a cube or cuboid (label key `t`).
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(optional, as = "Option<bool>")]
    pub face_diagonal: bool,
    /// Mark the angle between the space diagonal and the base (label key `w`, default α).
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(optional, as = "Option<bool>")]
    pub diagonal_angle: bool,
    /// Draw the inscribed sphere (cube, cone).
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(optional, as = "Option<bool>")]
    pub inscribed_sphere: bool,
    /// Hatched plane section (cube, cuboid).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub section: Option<SectionKind>,
}

// ---------------------------------------------------------------- D. Venn diagrams

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VennSpec {
    /// 2 or 3 sets.
    pub set_count: u8,
    /// Set names, default `["A","B","C"]` (only the first `set_count` are used).
    pub set_labels: Vec<String>,
    /// Draw the universal set rectangle.
    pub universe: bool,
    /// Universe name, default `H`.
    pub universe_label: String,
    /// Shaded (crosshatched) elementary regions. Region id = the lowercase letters of the sets that contain the
    /// region, in order (`a`, `b`, `ab`, `abc`, …); `out` = inside the universe but outside every set.
    pub shaded: Vec<String>,
    /// Optional text written into regions (elements or counts), keyed by region id.
    pub region_texts: BTreeMap<String, String>,
    /// Arrangement of the sets (A.7). Omitted = `standard` (overlapping circles).
    #[serde(default, skip_serializing_if = "VennLayout::is_standard")]
    #[ts(optional, as = "Option<VennLayout>")]
    pub layout: VennLayout,
    /// Print each set name in a box.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(optional, as = "Option<bool>")]
    pub boxed_names: bool,
}

/// Arrangement of the sets of a Venn diagram. Regions that cannot exist in a layout are absent (`venn_regions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VennLayout {
    /// Overlapping circles, every combination exists.
    #[default]
    Standard,
    /// B inside A (B ⊂ A); with three sets the chain C ⊂ B ⊂ A. Regions: `a`, `ab` (, `abc`).
    Nested,
    /// Separate circles without common elements. Regions: `a`, `b` (, `c`).
    Disjoint,
}

impl VennLayout {
    pub(crate) fn is_standard(&self) -> bool {
        *self == VennLayout::Standard
    }
}

// ---------------------------------------------------------------- E. number line

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NumberLineSpec {
    pub min: f64,
    pub max: f64,
    /// Tick spacing (> 0).
    pub step: f64,
    /// Label every n-th tick (1 = all).
    pub label_every: u32,
    /// 0–4 intervals, stacked in rows over the shared axis (first interval = lowest row).
    pub intervals: Vec<IntervalSpec>,
    /// Fill-in figure (2026-11-30): ids `tick:<value>` (e.g. `tick:-2`, `tick:2.5`) print that tick's number as an
    /// empty box; `interval:<k>` (0-based) does the same for an interval caption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blank_labels: Option<Vec<String>>,
    /// Single marked points on the axis (A.7), at most 12.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<NumberLinePoint>>")]
    pub points: Vec<NumberLinePoint>,
    /// Student-draws variant (A.7): `axis_only` prints just the axis; intervals and points are left out.
    #[serde(default, skip_serializing_if = "NumberLineBlank::is_none")]
    #[ts(optional, as = "Option<NumberLineBlank>")]
    pub blank: NumberLineBlank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NumberLineBlank {
    #[default]
    None,
    AxisOnly,
}

impl NumberLineBlank {
    pub(crate) fn is_none(&self) -> bool {
        *self == NumberLineBlank::None
    }
}

/// A single marked point on the number line: filled (`closed`) or empty dot with an optional label above it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NumberLinePoint {
    pub value: f64,
    #[serde(default = "yes")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct IntervalSpec {
    /// `None` = unbounded to the left (arrow).
    pub from: Option<Endpoint>,
    /// `None` = unbounded to the right (arrow).
    pub to: Option<Endpoint>,
    /// Optional caption, e.g. `x ≥ −2`.
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Endpoint {
    pub value: f64,
    /// Closed (filled dot, `≤ ≥`) vs open (hollow circle, `< >`).
    pub closed: bool,
}

// ---------------------------------------------------------------- F. statistical charts (ADR-022)

/// Chart types (ADR-022 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChartType {
    /// Oszlopdiagram: one series over the categories.
    Bar,
    /// Csoportosított oszlopdiagram: 2–3 series side by side per category.
    GroupedBar,
    /// Hisztogram: touching bars; categories are the class labels (`[0; 10[`).
    Histogram,
    /// Kördiagram: the first series' values as sectors.
    Pie,
    /// Vonaldiagram: each series as a polyline with markers.
    Line,
    /// Pontdiagram: `points`.
    Scatter,
    /// Doboz-ábra: from `raw` data or a given `five_number` summary.
    BoxPlot,
}

/// What a pie sector's label shows next to the category name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PieLabel {
    #[default]
    Percent,
    Angle,
    Value,
    None,
}

/// Student-draws variants of a chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChartBlank {
    #[default]
    None,
    /// Axes, scale, grid and category names only; the data is drawn by the student.
    AxesOnly,
    /// The data is drawn, but every value label is an empty box the student fills in by reading the chart.
    ValuesHidden,
}

/// One data series (values per category, in category order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

/// F. Statistical chart. Bars, histograms, pies and lines use `categories` + `series`; scatter uses `points`; box
/// plots use `raw` (or `five_number`). Every value is printed in the Hungarian format; fills follow the B&W palette
/// in series order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChartSpec {
    pub chart: ChartType,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    /// Scatter points `[x, y]`.
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    /// Raw data for a box plot.
    #[serde(default)]
    pub raw: Vec<f64>,
    /// A box plot's summary given directly: minimum, Q1, median, Q3, maximum (used when `raw` is empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub five_number: Option<[f64; 5]>,
    /// Horizontal axis title (`pontszám`).
    #[serde(default)]
    pub x_title: String,
    /// Vertical axis title (`gyakoriság`).
    #[serde(default)]
    pub y_title: String,
    /// Value axis; automatic ("nice" scale, from 0 for bars) when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y_step: Option<f64>,
    /// Scatter horizontal axis; automatic when omitted. Box plots use `y_*` for their (horizontal) axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x_step: Option<f64>,
    /// Numbers on bars / at line points.
    #[serde(default)]
    pub value_labels: bool,
    #[serde(default)]
    pub pie_show: PieLabel,
    /// Legend (automatic for 2–3 series when omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub legend: Option<bool>,
    /// Horizontal grid lines at the value ticks.
    #[serde(default = "yes")]
    pub grid: bool,
    #[serde(default)]
    pub blank: ChartBlank,
    /// Fill of each series (bars) or sector (pie), in order; missing entries follow the palette.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Fill>>")]
    pub fills: Vec<Fill>,
}

/// The black-and-white fill palette for chart series and shaded regions, in palette order (ADR-021 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Fill {
    /// Diagonal hatching.
    Diagonal,
    /// Cross-hatching.
    Cross,
    /// Horizontal lines.
    Horizontal,
    /// Dots.
    Dotted,
    /// Solid black.
    Solid,
    /// White (outline only).
    White,
}

// ---------------------------------------------------------------- G. graphs (graph theory)

/// One vertex. `id` is what edges refer to; `label` is printed (empty → `id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GraphVertex {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// Position for the `manual` layout, in any unit, y pointing up (scaled to fit the print width).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pos: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EdgeStyle {
    #[default]
    Solid,
    Dashed,
    Bold,
}

/// One edge between vertex ids `a` and `b`. `a == b` is a loop; repeated pairs are multiple edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GraphEdge {
    pub a: String,
    pub b: String,
    /// Weight or name printed beside the edge (`12 km`).
    #[serde(default)]
    pub label: String,
    /// Arrow from `a` to `b`.
    #[serde(default)]
    pub directed: bool,
    #[serde(default)]
    pub style: EdgeStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GraphLayout {
    /// Regular polygon, first vertex at the top, clockwise (two vertices side by side).
    #[default]
    Circle,
    /// Rows of ⌈√n⌉ vertices.
    Grid,
    /// Each vertex at its `pos`.
    Manual,
    /// Deterministic force layout (fixed start and iteration count).
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VertexStyle {
    /// Filled dot, label beside it.
    #[default]
    Dot,
    /// Label inside a small circle.
    RingLabel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GraphBlank {
    #[default]
    None,
    /// Vertices (and degrees, if shown) only; the student draws the edges.
    VerticesOnly,
}

/// G. Graph (graph theory): up to 20 vertices and 60 edges; loops and multiple edges allowed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GraphSpec {
    pub vertices: Vec<GraphVertex>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub layout: GraphLayout,
    #[serde(default)]
    pub vertex_style: VertexStyle,
    /// Prints each vertex's degree (a loop counts 2) beside it.
    #[serde(default)]
    pub show_degrees: bool,
    #[serde(default)]
    pub blank: GraphBlank,
    /// With the `manual` layout: every `pos` is in millimetres on paper (vertices dragged in the studio), drawn at
    /// that size and only shrunk when wider than the print width. Without it manual positions are scaled to the
    /// full width (a map typed in any unit). Ignored by the other layouts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub positions_mm: bool,
}

// ---------------------------------------------------------------- H. geometry construction scene (ADR-023)

/// How a point of a [`GeometrySpec`] is obtained. Points are evaluated in list order; a definition may only refer
/// to points earlier in the list, and to objects whose points are all earlier ([`DiagramError::UnknownReference`]
/// otherwise). Coordinates are in any unit with y pointing up; the scene is scaled to the print width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum PointDef {
    /// A free point: the only kind the teacher can drag.
    Free { x: f64, y: f64 },
    /// The midpoint of `a` and `b`.
    Midpoint { a: String, b: String },
    /// `a + t·(b − a)`: `t = 0` is `a`, `t = 1` is `b` (any real `t`, so also beyond the segment).
    OnSegment { a: String, b: String, t: f64 },
    /// On a circle object, at `angle_deg` measured counter-clockwise from the positive x direction.
    OnCircle { circle: String, angle_deg: f64 },
    /// An intersection of two objects (segments, rays and lines count as whole lines; circles). `which` (0 or 1)
    /// picks one of two points: along the line's direction `a → b` for a line and a circle, to the left of the
    /// centre line `c₁ → c₂` first for two circles.
    Intersection {
        a: String,
        b: String,
        #[serde(default)]
        which: u8,
    },
    /// The foot of the perpendicular from `p` to a segment, ray or line object (the whole line).
    Foot { p: String, line: String },
    /// `p` rotated about `center` by `degrees` (counter-clockwise).
    Rotate { p: String, center: String, degrees: f64 },
    /// `p` moved by a vector object.
    Translate { p: String, by: String },
    /// Vertex `k` (0-based) of a regular `n`-gon with circumradius `r` around `center`; vertex 0 is at
    /// `start_deg` (default 90°: at the top), the others follow counter-clockwise.
    RegularPolygonVertex {
        center: String,
        r: f64,
        n: u32,
        k: u32,
        #[serde(default = "deg90")]
        start_deg: f64,
    },
}

fn deg90() -> f64 {
    90.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeoPoint {
    pub id: String,
    pub def: PointDef,
    /// The printed name; missing = the id, `""` = no name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    /// Draws the point as a dot (vertices of polygons usually have none).
    #[serde(default)]
    pub dot: bool,
}

/// Line style of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GeoStyle {
    /// Main line of the figure.
    #[default]
    Main,
    /// Thin line (auxiliary, but solid).
    Thin,
    /// Dashed (auxiliary or hidden edge).
    Dashed,
    /// Construction only: used by other points, not printed.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DimensionKind {
    /// A dimension line with arrowheads and extension lines.
    #[default]
    Arrow,
    /// A curly brace.
    Brace,
}

/// What an object draws. Point references are point ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum GeoShape {
    Segment {
        a: String,
        b: String,
    },
    /// From `a` through `b`, extended beyond `b`.
    Ray {
        a: String,
        b: String,
    },
    /// Through `a` and `b`, extended both ways.
    Line {
        a: String,
        b: String,
    },
    /// A closed polygon through 3 or more points.
    Polygon {
        points: Vec<String>,
    },
    /// Centre and either a point on the circle (`through`) or a radius `r`.
    Circle {
        center: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        through: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        r: Option<f64>,
    },
    /// Arc around `center` from `from` counter-clockwise to the ray toward `to` (radius |center − from|).
    Arc {
        center: String,
        from: String,
        to: String,
    },
    /// A circular sector, bounded like [`GeoShape::Arc`] plus the two radii.
    Sector {
        center: String,
        from: String,
        to: String,
    },
    /// An arrow from `from` to `to`. A plain label gets its arrows from the renderer: `a + b` prints as a⃗ + b⃗,
    /// `AB` as AB with an arrow over both letters.
    Vector {
        from: String,
        to: String,
    },
    /// 1–3 arcs in the (convex) angle at `vertex` between the rays toward `from` and `to`; label = angle name.
    AngleMark {
        vertex: String,
        from: String,
        to: String,
        #[serde(default = "one")]
        arcs: u8,
    },
    /// The Hungarian right-angle mark (quarter arc with a dot) at `vertex`.
    RightAngle {
        vertex: String,
        from: String,
        to: String,
    },
    /// 1–3 equal-length ticks across segment `a`–`b`.
    EqualTicks {
        a: String,
        b: String,
        #[serde(default = "one")]
        count: u8,
    },
    /// 1–3 parallel chevrons on segment `a`–`b`.
    ParallelMarks {
        a: String,
        b: String,
        #[serde(default = "one")]
        count: u8,
    },
    /// A dimension (arrow line or brace) beside `a`–`b`, away from the figure (`flip` puts it on the other
    /// side); label = the length text.
    Dimension {
        a: String,
        b: String,
        #[serde(default)]
        kind: DimensionKind,
        #[serde(default)]
        flip: bool,
    },
    /// Free text (the label) centred at a position.
    Text {
        x: f64,
        y: f64,
    },
    /// Diagonal hatching of the polygon through `points`.
    Hatch {
        points: Vec<String>,
    },
}

fn one() -> u8 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeoObject {
    /// Needed only when a point refers to the object (intersections, feet, points on a circle) or the Studio
    /// selects it; may be empty otherwise.
    #[serde(default)]
    pub id: String,
    pub shape: GeoShape,
    #[serde(default)]
    pub style: GeoStyle,
    /// Printed next to the object ("5 cm", "k", "α"; a vector's plain name gets its arrow); empty = none.
    #[serde(default)]
    pub label: String,
    /// Not printed (kept for construction), independent of the line style so showing it again restores it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub hidden: bool,
}

impl GeoObject {
    /// True when the object is not printed (`hidden`, or the legacy `hidden` style).
    pub fn is_hidden(&self) -> bool {
        self.hidden || self.style == GeoStyle::Hidden
    }
}

/// H. Plane geometry construction scene (ADR-023): a construction DAG of points plus objects drawn from them.
/// At most 60 points and 120 objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeometrySpec {
    pub points: Vec<GeoPoint>,
    #[serde(default)]
    pub objects: Vec<GeoObject>,
    /// Prints "Az ábra nem méretarányos." under the figure (labels may contradict the drawn sizes).
    #[serde(default)]
    pub schematic: bool,
    /// Point or object ids whose label prints as an empty box for the student.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blank_labels: Option<Vec<String>>,
}

/// Why a construction step cannot be carried out (with [`DiagramError::ConstructionFailed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConstructionFailure {
    /// Two lines are parallel (no intersection).
    Parallel,
    /// A line misses a circle, or two circles do not meet.
    NoIntersection,
    /// Two points that define a line, circle or angle coincide.
    Degenerate,
    /// The object has the wrong type for this step (e.g. a circle where a line is needed).
    WrongObject,
    /// A number is out of range (polygon `n` outside 3–20, `k ≥ n`, a radius ≤ 0, a non-finite value).
    BadParameter,
}

fn yes() -> bool {
    true
}

/// True when `id` is listed in an optional blank-label list.
pub(crate) fn is_blank(list: Option<&Vec<String>>, id: &str) -> bool {
    list.is_some_and(|l| l.iter().any(|x| x.trim() == id))
}

// ---------------------------------------------------------------- I. probability tree (ADR-021 Notes A.8)

/// One node of a probability tree: the outcome it stands for, the probability on the edge leading into it, and its
/// own branches. Probabilities are free text (`0,3`, `1/6`, `p`); a point instead of the decimal comma is accepted
/// and printed as a comma.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TreeNode {
    /// Printed at the node (`F`, `piros`, `6_1`); may be empty.
    #[serde(default)]
    pub label: String,
    /// Printed on the edge into this node.
    #[serde(default)]
    pub prob: String,
    /// At most 6 branches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<TreeNode>>")]
    pub children: Vec<TreeNode>,
    /// For a leaf with the product column on: replaces the computed product (`0,09`, `p · q`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub result: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TreeOrientation {
    /// Root on the left, leaves on the right.
    #[default]
    LeftToRight,
    /// Root on top, leaves at the bottom.
    TopDown,
}

/// I. Probability tree: 1–4 levels, at most 6 branches per node and 64 leaves. The first level is `branches`
/// (the children of the start); deeper levels are nested `children`. A uniform tree (coin tossed twice) is just
/// the same branches repeated under every node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TreeSpec {
    /// Printed at the start of the tree (`Start`); empty draws a small dot.
    #[serde(default)]
    pub root: String,
    pub branches: Vec<TreeNode>,
    #[serde(default)]
    pub orientation: TreeOrientation,
    /// Prints the outcome of every leaf (`FF`) next to it. Implied by `show_product`.
    #[serde(default)]
    pub show_outcomes: bool,
    /// Prints `P(FF) = 0,09` next to every leaf: the product of the edge labels on its path (a number when they
    /// are all numbers, else the labels joined with `·`), or the leaf's own `result`.
    #[serde(default)]
    pub show_product: bool,
}

// ---------------------------------------------------------------- outputs

/// A rendered diagram: print-safe black-and-white SVG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RenderedDiagram {
    pub svg: String,
    /// viewBox width/height in SVG user units (1 unit = 1 px at 96 dpi).
    pub width: f64,
    pub height: f64,
    /// Short Hungarian description (accessibility / alt text), e.g. "Derékszögű háromszög, c = 10 cm".
    pub alt_hu: String,
}

/// Render options (ADR-021 §5). `RenderOpts::default()` gives exactly the output of [`crate::render`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RenderOpts {
    /// Printed width of the figure in millimetres. Kinds that support physical sizing scale fonts, strokes and dots
    /// so they print at a constant size; the five original kinds ignore it until their reviewed opt-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub print_width_mm: Option<f64>,
}

/// What a clickable region of a rendered diagram stands for (Diagram Studio overlay; never exported).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HitKind {
    /// An area that can be shaded (Venn region) or selected as a whole (box of a box plot).
    Region,
    /// A chart bar (`bar:<series>:<category>`).
    Bar,
    /// A pie sector (`sector:<category>`).
    Sector,
    /// A data point (`point:<series>:<index>`), a graph vertex (`vertex:<id>`) or a geometry point
    /// (`point:<id>`) or a probability-tree node (`node:<i>.<j>…`, child indices from the root).
    Point,
    /// A drawn geometry object (`object:<index in GeometrySpec::objects>`).
    Object,
}

/// How a geometry scene's units map onto its rendered SVG (the Studio drags free points with it): a scene point
/// `(x, y)` is drawn at `(origin_x + x·scale, origin_y − y·scale)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeometryFrame {
    pub scale: f64,
    pub origin_x: f64,
    pub origin_y: f64,
}

/// Clickable region of a rendered diagram, in the SVG's own coordinates (ADR-021 §6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HitRegion {
    /// Stable id within the spec (for Venn: the region ids of [`VennSpec::shaded`]).
    pub id: String,
    pub kind: HitKind,
    /// SVG path data.
    pub path: String,
}

/// Clickable elementary region of a Venn diagram (Diagram Studio click-to-shade overlay; not part of the export).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VennRegion {
    pub id: String,
    /// SVG path data in the same coordinate system as the rendered SVG.
    pub path: String,
}

/// Why a spec cannot be rendered. Stable codes; Hungarian copy is chosen by the frontend.
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, Deserialize, TS)]
#[serde(tag = "code", rename_all = "snake_case")]
#[ts(export)]
pub enum DiagramError {
    /// Sides violate the strict triangle inequality or are not positive.
    #[error("invalid triangle")]
    InvalidTriangle,
    /// An axis/interval range is empty or inverted, or a step is not positive.
    #[error("invalid range")]
    InvalidRange,
    /// A dimension is zero/negative/non-finite.
    #[error("invalid dimension")]
    InvalidDimension,
    /// Too many/few functions, sets or intervals.
    #[error("invalid count")]
    InvalidCount,
    /// Data values are missing, non-finite, or do not fit the chart (e.g. negative pie values, a series shorter
    /// than the category list).
    #[error("invalid data")]
    InvalidData,
    /// A geometry point or object refers to an id that is missing or not yet defined at that step.
    #[error("unknown reference {id}")]
    UnknownReference { id: String },
    /// A geometry construction step cannot be carried out; `id` is the point (or object) that fails.
    #[error("construction failed at {id}: {reason:?}")]
    ConstructionFailed { id: String, reason: ConstructionFailure },
}
