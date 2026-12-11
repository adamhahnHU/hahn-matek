//! Native `.docx` writer (ADR-008 §2, INV-05): hand-written OOXML parts, OMML equations from
//! `hm_math_core::to_omml`, figures as 300 DPI PNG plus the original SVG (`asvg:svgBlip`, Word 2016+ vector).
//!
//! Numbering decision: task numbers (`1.`) and sub-part labels (`a)`) are written as **explicit text runs** with a
//! hanging indent, not Word list numbering (`numbering.xml`). The app owns numbering (it renumbers on reorder); in
//! Word, explicit labels survive copy-paste between documents, deleting a task and re-saving in older Word versions
//! without list-restart surprises, and teachers can see and edit them directly.
//!
//! Fonts: Cambria for text and Cambria Math for equations. Both ship with every Office install on Windows and macOS
//! and cover the whole Hungarian alphabet, so the editable document looks the same everywhere without embedding
//! fonts; the PDF (the print path) uses the embedded Libertinus Serif / New Computer Modern Math.
//!
//! Output is deterministic: fixed entry order, fixed zip timestamps, no creation dates in `docProps/core.xml`.

use std::fmt::Write as _;
use std::io::Write as _;

use hm_math_core::doc::{Block, FigureAlign, FigureItem, Inline, ListStyle, TableRow};
use hm_store::model::{AnswerSpace, CellStyle, HAlign, PointsPlacement, Worksheet};

use crate::answer;
use crate::content::{self, Engines, FigureData, GuideView, ResolvedFigure, Sheet, Task};
use crate::header::{CellContent, RowView};
use crate::images::{self, ImageKind};
use crate::page::DOCX_RASTER_DPI;
use crate::xml::escape;
use crate::{AssetSource, DocxOutput, ExportError, ExportWarning, PrintPrefs, Variant, WarningCode};

/// A4 in twips and 20 mm margins.
const PAGE_W: u32 = 11906;
const PAGE_H: u32 = 16838;
const MARGIN: u32 = 1134;
const TEXT_W: u32 = PAGE_W - 2 * MARGIN;
/// 8 mm column gap.
const COL_GAP: u32 = 454;
const EMU_PER_MM: f64 = 36_000.0;

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const NS_ASVG: &str = "http://schemas.microsoft.com/office/drawing/2016/SVG/main";
const SVG_EXT_URI: &str = "{96DAC541-7B7A-43D3-8B79-37D633B846F1}";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// Millimetres → EMU (English Metric Units, 36 000 per mm), rounded, at least 1.
pub(crate) fn mm_to_emu(mm: f64) -> u64 {
    let v = (mm * EMU_PER_MM).round();
    if v.is_finite() && v >= 1.0 {
        // Bounded by the page size in practice; saturating conversion for absurd inputs.
        v.min(1.0e12) as u64
    } else {
        1
    }
}

pub(crate) fn export(
    ws: &Worksheet,
    variant: Variant,
    prefs: &PrintPrefs,
    assets: &dyn AssetSource,
    engines: &Engines,
) -> Result<DocxOutput, ExportError> {
    let mut warnings = Vec::new();
    let sheet = content::prepare(ws, variant, prefs, assets, engines, &mut warnings)?;
    let mut w = DocWriter {
        body: String::with_capacity(32 * 1024),
        engines,
        media: Vec::new(),
        rels: Vec::new(),
        warnings: &mut warnings,
        task: 0,
        drawing_id: 0,
        wrap_open: false,
        nest: 0,
        keyed: false,
        column_mm: if sheet.two_columns {
            (f64::from(TEXT_W - COL_GAP) / 2.0) / 56.692_9
        } else {
            f64::from(TEXT_W) / 56.692_9
        },
    };
    w.header(&sheet);
    for task in &sheet.tasks {
        w.task(&sheet, task);
    }
    w.final_section(&sheet);
    let DocWriter {
        body, media, rels, ..
    } = w;
    let bytes = package(ws, &sheet, &body, &media, &rels).map_err(|e| ExportError::DocxPackage {
        detail: e.to_string(),
    })?;
    Ok(DocxOutput { bytes, warnings })
}

struct Media {
    path: String,
    bytes: Vec<u8>,
}

struct DocWriter<'a> {
    body: String,
    engines: &'a Engines,
    media: Vec<Media>,
    /// (rId, target) of image relationships.
    rels: Vec<(String, String)>,
    warnings: &'a mut Vec<ExportWarning>,
    task: u32,
    drawing_id: u32,
    column_mm: f64,
    /// A wrapped figure is floating beside the text written since (ADR-026); [`Self::close_wrap`] ends it.
    wrap_open: bool,
    /// Depth inside list items, table cells and the scoring guide: wrap is task-level only (as in the editor).
    nest: u32,
    /// Printing the solution sheet's filled answer spaces (ADR-027): keys go in.
    keyed: bool,
}

/// Paragraph properties used by the writer.
#[derive(Default, Clone)]
struct Para<'s> {
    style: Option<&'s str>,
    keep_next: bool,
    keep_lines: bool,
    indent_left: u32,
    hanging: u32,
    align: Option<&'s str>,
    extra: &'s str,
}

impl Para<'_> {
    fn open(&self) -> String {
        let mut p = String::from("<w:p><w:pPr>");
        if let Some(s) = self.style {
            let _ = write!(p, "<w:pStyle w:val=\"{s}\"/>");
        }
        if self.keep_next {
            p.push_str("<w:keepNext/>");
        }
        if self.keep_lines {
            p.push_str("<w:keepLines/>");
        }
        p.push_str(self.extra);
        if self.indent_left > 0 || self.hanging > 0 {
            let _ = write!(
                p,
                "<w:ind w:left=\"{}\" w:hanging=\"{}\"/>",
                self.indent_left, self.hanging
            );
        }
        if let Some(a) = self.align {
            let _ = write!(p, "<w:jc w:val=\"{a}\"/>");
        }
        p.push_str("</w:pPr>");
        p
    }
}

fn run(text: &str, rpr: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let rpr = if rpr.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{rpr}</w:rPr>")
    };
    format!(
        "<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        escape(text)
    )
}

impl DocWriter<'_> {
    fn warn(&mut self, code: WarningCode, detail: String) {
        self.warnings.push(ExportWarning {
            code,
            task: (self.task > 0).then_some(self.task),
            detail,
        });
    }

    // ---------------------------------------------------------------- header

    fn header(&mut self, sheet: &Sheet) {
        if sheet.solutions {
            self.simple_para("HMTitle", &sheet.solutions_title());
            if !sheet.title.is_empty() {
                self.simple_para("HMSubtitle", &sheet.title.clone());
            }
            self.total_line(sheet);
        } else {
            let rows = crate::header::rows(sheet, &sheet.header);
            for r in rows.iter().filter(|r| r.above_title) {
                self.header_row(sheet, r);
            }
            if sheet.header.title.show {
                self.title_lines(sheet);
            }
            for r in rows.iter().filter(|r| !r.above_title) {
                self.header_row(sheet, r);
            }
        }
        if sheet.solutions || sheet.header.rule_below {
            self.body
                .push_str("<w:p><w:pPr><w:pStyle w:val=\"HMRule\"/></w:pPr></w:p>");
        } else {
            self.body.push_str(
                "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"120\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>",
            );
        }
        if sheet.two_columns {
            // End of the one-column header section; the body section below has two columns.
            let _ = write!(
                self.body,
                "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:sectPr>{}</w:sectPr></w:pPr></w:p>",
                section_props(1, sheet.style.page_numbers, false)
            );
        }
    }

    fn simple_para(&mut self, style: &str, text: &str) {
        let _ = write!(
            self.body,
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{}</w:p>",
            run(text, "")
        );
    }

    fn title_lines(&mut self, sheet: &Sheet) {
        let title = if sheet.title.is_empty() {
            "Feladatlap".to_string()
        } else {
            sheet.title.clone()
        };
        let t = &sheet.header.title;
        let jc = if t.align == HAlign::Left { "left" } else { "center" };
        let half_pts = (t.size.points() * 2.0).round() as u32;
        let _ = write!(
            self.body,
            "<w:p><w:pPr><w:pStyle w:val=\"HMTitle\"/><w:jc w:val=\"{jc}\"/></w:pPr>{}</w:p>",
            run(
                &title,
                &format!("<w:sz w:val=\"{half_pts}\"/><w:szCs w:val=\"{half_pts}\"/>")
            )
        );
        if t.show_subtitle && !sheet.subtitle.is_empty() {
            let sub = (half_pts * 3 / 4).max(2);
            let _ = write!(
                self.body,
                "<w:p><w:pPr><w:pStyle w:val=\"HMSubtitle\"/><w:jc w:val=\"{jc}\"/></w:pPr>{}</w:p>",
                run(
                    &sheet.subtitle,
                    &format!("<w:sz w:val=\"{sub}\"/><w:szCs w:val=\"{sub}\"/>")
                )
            );
        }
    }

    fn total_line(&mut self, sheet: &Sheet) {
        if sheet.total_points == 0 {
            return;
        }
        let _ = write!(
            self.body,
            "<w:p><w:pPr><w:pStyle w:val=\"HMTotal\"/></w:pPr>{}{}{}</w:p>",
            run("Összesen: ", ""),
            run(&sheet.total_points.to_string(), "<w:b/>"),
            run(" pont", "")
        );
    }

    /// A tiny paragraph between two tables (adjacent tables would merge in Word).
    fn table_gap(&mut self) {
        self.body.push_str(
            "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"150\" w:lineRule=\"exact\"/></w:pPr></w:p>",
        );
    }

    /// One header row as its own borderless fixed-layout table (ADR-018 §3): grid columns proportional to the cell
    /// weights, a narrow gutter column between cells, a label column + bordered box column for box cells, dotted
    /// right tabs for lines (so they stay editable text in Word).
    fn header_row(&mut self, sheet: &Sheet, row: &RowView) {
        if row.cells.iter().any(|(_, c)| *c == CellContent::ScoreTable) {
            self.score_tables(sheet);
            return;
        }
        const GUTTER: u32 = 340;
        const INSET: u32 = 80;
        let n = u32::try_from(row.cells.len()).unwrap_or(1).max(1);
        let total_w: u32 = row.cells.iter().map(|(w, _)| u32::from(*w)).sum::<u32>().max(1);
        let avail = TEXT_W - GUTTER * (n - 1);
        let est = |s: &str| u32::try_from(s.chars().count()).unwrap_or(0) * 112;

        let has_box = row
            .cells
            .iter()
            .any(|(_, c)| matches!(c, CellContent::Field(f) if f.style == CellStyle::Box));
        let va = if has_box { "center" } else { "bottom" };
        let mut grid = String::new();
        let mut tcs = String::new();
        let mut min_h = 400u32;
        for (i, (weight, content)) in row.cells.iter().enumerate() {
            let w = avail * u32::from(*weight) / total_w;
            if i > 0 {
                grid.push_str(&format!("<w:gridCol w:w=\"{GUTTER}\"/>"));
                tcs.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{GUTTER}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/></w:pPr></w:p></w:tc>"
                ));
            }
            let CellContent::Field(f) = content else {
                grid.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
                tcs.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/></w:pPr></w:p></w:tc>"
                ));
                continue;
            };
            let label = f.label.clone().unwrap_or_default();
            let value = f.value.clone().unwrap_or_default();
            let suffix = f.suffix.clone().unwrap_or_default();
            let val_run = run(&value, if f.strong { "<w:b/>" } else { "" });
            match f.style {
                CellStyle::Text => {
                    let jc = match f.align {
                        HAlign::Left => "left",
                        HAlign::Center => "center",
                        HAlign::Right => "right",
                    };
                    let lab = if label.is_empty() {
                        String::new()
                    } else {
                        run(&format!("{label} "), "")
                    };
                    let suf = if suffix.is_empty() {
                        String::new()
                    } else {
                        run(&format!(" {suffix}"), "")
                    };
                    grid.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
                    tcs.push_str(&format!(
                        "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:vAlign w:val=\"{va}\"/></w:tcPr>\
                         <w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/><w:jc w:val=\"{jc}\"/></w:pPr>{lab}{val_run}{suf}</w:p></w:tc>"
                    ));
                }
                CellStyle::Line => {
                    let lab = if label.is_empty() {
                        String::new()
                    } else {
                        run(&format!("{label} "), "")
                    };
                    let tab_pos = w.saturating_sub(if suffix.is_empty() { 0 } else { est(&suffix) + 60 });
                    let suf = if suffix.is_empty() {
                        String::new()
                    } else {
                        run(&suffix, "")
                    };
                    grid.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
                    tcs.push_str(&format!(
                        "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:vAlign w:val=\"{va}\"/></w:tcPr>\
                         <w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{tab_pos}\"/></w:tabs></w:pPr>\
                         {lab}{val_run}<w:r><w:tab/></w:r>{suf}</w:p></w:tc>"
                    ));
                }
                CellStyle::Box => {
                    let square = f.square();
                    let box_min = if square { 454 } else { 397 };
                    min_h = min_h.max(box_min);
                    let box_w = if square {
                        454.min(w)
                    } else if label.is_empty() {
                        w
                    } else {
                        w.saturating_sub((est(&label) + 100).min(w * 6 / 10))
                    };
                    let lab_w = w - box_w;
                    if lab_w > 0 {
                        grid.push_str(&format!("<w:gridCol w:w=\"{lab_w}\"/>"));
                        tcs.push_str(&format!(
                            "<w:tc><w:tcPr><w:tcW w:w=\"{lab_w}\" w:type=\"dxa\"/><w:vAlign w:val=\"center\"/></w:tcPr>\
                             <w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/></w:pPr>{}</w:p></w:tc>",
                            run(&label, "")
                        ));
                    }
                    grid.push_str(&format!("<w:gridCol w:w=\"{box_w}\"/>"));
                    let inner = box_w.saturating_sub(2 * INSET);
                    let body = if square {
                        format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/><w:jc w:val=\"center\"/></w:pPr>{val_run}</w:p>"
                        )
                    } else {
                        format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/><w:tabs><w:tab w:val=\"right\" w:pos=\"{inner}\"/></w:tabs></w:pPr>\
                             {val_run}<w:r><w:tab/></w:r>{}</w:p>",
                            run(&suffix, "")
                        )
                    };
                    let b = "w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"";
                    tcs.push_str(&format!(
                        "<w:tc><w:tcPr><w:tcW w:w=\"{box_w}\" w:type=\"dxa\"/>\
                         <w:tcBorders><w:top {b}/><w:left {b}/><w:bottom {b}/><w:right {b}/></w:tcBorders>\
                         <w:tcMar><w:left w:w=\"{INSET}\" w:type=\"dxa\"/><w:right w:w=\"{INSET}\" w:type=\"dxa\"/></w:tcMar>\
                         <w:vAlign w:val=\"center\"/></w:tcPr>{body}</w:tc>"
                    ));
                }
            }
        }
        let _ = write!(
            self.body,
            "<w:tbl><w:tblPr><w:tblW w:w=\"{TEXT_W}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>\
             <w:tblBorders><w:top w:val=\"nil\"/><w:left w:val=\"nil\"/><w:bottom w:val=\"nil\"/>\
             <w:right w:val=\"nil\"/><w:insideH w:val=\"nil\"/><w:insideV w:val=\"nil\"/></w:tblBorders>\
             <w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar>\
             <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr><w:trPr><w:cantSplit/><w:trHeight w:val=\"{min_h}\"/></w:trPr>{tcs}</w:tr></w:tbl>"
        );
        self.table_gap();
    }

    /// The points table (`1.` `2.` … `Össz.` / `Max.` / `Elért`) as a centred bordered Word table.
    fn score_tables(&mut self, sheet: &Sheet) {
        let chunks = crate::header::score_table_columns(sheet);
        let n = chunks.first().map_or(1, Vec::len).max(1);
        const LABEL_W: u32 = 850;
        let cw = (624u32).min((TEXT_W - LABEL_W) / u32::try_from(n).unwrap_or(1));
        let b = "w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"";
        for chunk in &chunks {
            let mut grid = format!("<w:gridCol w:w=\"{LABEL_W}\"/>");
            for _ in chunk {
                grid.push_str(&format!("<w:gridCol w:w=\"{cw}\"/>"));
            }
            let cell = |w: u32, text: &str, bold: bool| {
                format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:vAlign w:val=\"center\"/></w:tcPr>\
                     <w:p><w:pPr><w:pStyle w:val=\"HMHeaderCell\"/><w:jc w:val=\"center\"/></w:pPr>{}</w:p></w:tc>",
                    run(
                        text,
                        &format!("{}<w:sz w:val=\"19\"/>", if bold { "<w:b/>" } else { "" })
                    )
                )
            };
            let mut head = cell(LABEL_W, "", false);
            let mut maxs = cell(LABEL_W, "Max.", false);
            let mut got = cell(LABEL_W, "Elért", false);
            for (h, m) in chunk {
                head.push_str(&cell(cw, h, true));
                maxs.push_str(&cell(cw, m, false));
                got.push_str(&cell(cw, "", false));
            }
            let tr = |h: u32, cells: &str| {
                format!("<w:tr><w:trPr><w:cantSplit/><w:trHeight w:val=\"{h}\"/></w:trPr>{cells}</w:tr>")
            };
            let _ = write!(
                self.body,
                "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:jc w:val=\"center\"/><w:tblLayout w:type=\"fixed\"/>\
                 <w:tblBorders><w:top {b}/><w:left {b}/><w:bottom {b}/><w:right {b}/><w:insideH {b}/><w:insideV {b}/></w:tblBorders>\
                 <w:tblCellMar><w:left w:w=\"40\" w:type=\"dxa\"/><w:right w:w=\"40\" w:type=\"dxa\"/></w:tblCellMar>\
                 <w:tblLook w:val=\"0000\"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{}{}{}</w:tbl>",
                tr(340, &head),
                tr(340, &maxs),
                tr(454, &got)
            );
            self.table_gap();
        }
    }

    // ---------------------------------------------------------------- tasks

    fn task(&mut self, sheet: &Sheet, task: &Task) {
        self.task = task.number;
        // Heading: bold `1. feladat`, points right-aligned on a tab stop (same baseline) or after the number.
        let mut heading = run(&sheet.style.task_label(task.number), "<w:b/>");
        // Solution sheet: the source as a small muted tag on the heading line (as in the PDF).
        if sheet.solutions
            && let Some(label) = &task.source_label
        {
            heading.push_str(&run(
                &format!("\u{2003}{label}"),
                "<w:color w:val=\"404040\"/><w:sz w:val=\"17\"/>",
            ));
        }
        if let Some(p) = task.points {
            match sheet.style.points_placement {
                PointsPlacement::Right => {
                    let _ = write!(heading, "<w:r><w:tab/></w:r>{}", run(&format!("({p} pont)"), ""));
                }
                PointsPlacement::AfterNumber => heading.push_str(&run(&format!(" ({p} pont)"), "")),
                PointsPlacement::ScoreBox if !sheet.solutions => {
                    let _ = write!(
                        heading,
                        "<w:r><w:tab/></w:r>{}",
                        run(
                            &format!("\u{2003}\u{2003}\u{2003}/ {p} p\u{2002}"),
                            "<w:bdr w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"000000\"/>"
                        )
                    );
                }
                PointsPlacement::ScoreBox => {
                    let _ = write!(heading, "<w:r><w:tab/></w:r>{}", run(&format!("({p} pont)"), ""));
                }
                PointsPlacement::Hidden => {}
            }
        }
        let _ = write!(
            self.body,
            "<w:p><w:pPr><w:pStyle w:val=\"HMTaskHeading\"/></w:pPr>{heading}</w:p>"
        );
        let mut paras: Vec<String> = Vec::new();
        if sheet.solutions {
            self.blocks(&task.body, task, "HMStatement", 0, &mut paras);
            self.close_wrap(&mut paras);
            // Only the filled answer spaces (manual tasks): they are the solution, no "nincs megoldás" line.
            let keys_only = task.guide.is_none() && task.solution.is_none() && task.answers.has_keys();
            if !keys_only {
                paras.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMSolutionLabel\"/></w:pPr>{}</w:p>",
                    run("Megoldás", "")
                ));
            }
            match (&task.guide, &task.solution) {
                (Some(guide), _) => self.guide(guide, task, &mut paras),
                (None, Some(sol)) => {
                    self.blocks(sol, task, "HMBody", 0, &mut paras);
                    self.close_wrap(&mut paras);
                }
                (None, None) if keys_only => {}
                (None, None) => paras.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMNoSolution\"/></w:pPr>{}</w:p>",
                    run("Ehhez a feladathoz még nincs megoldás.", "")
                )),
            }
            self.answer_keys(task, &mut paras);
        } else {
            self.student_body(task, &mut paras);
            self.close_wrap(&mut paras);
            if sheet.style.show_source_on_student_sheet
                && let Some(label) = &task.source_label
            {
                paras.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMSource\"/></w:pPr>{}</w:p>",
                    run(label, "")
                ));
            }
            for space in &task.answers.end {
                self.answer(space, 0, &mut paras);
            }
        }
        // Keep compact tasks together on one page; let long multi-subpart tasks break naturally so Word never
        // pushes a tall Task 1 off Page 1 leaving only the header.
        let paras = merge_anchors(paras);
        // Counted before the spacers between touching tables, which are not content.
        let keep_whole = paras.len() <= 12;
        let paras = separate_tables(paras);
        let last = paras.len().saturating_sub(1);
        for (i, p) in paras.into_iter().enumerate() {
            let p = if keep_whole && i < last {
                p.replacen("<w:pPr>", "<w:pPr><w:keepNext/>", 1)
            } else {
                p
            };
            self.body.push_str(&p);
        }
    }

    /// The official scoring guide (ADR-020) as real Word tables: step | pont | megjegyzés, `Összesen` row, a heavier
    /// rule above a new gondolati egység, alternative headings and `Megjegyzés:` paragraphs.
    fn guide(&mut self, g: &GuideView, task: &Task, out: &mut Vec<String>) {
        self.nest += 1;
        self.guide_inner(g, task, out);
        self.nest -= 1;
    }

    fn guide_inner(&mut self, g: &GuideView, task: &Task, out: &mut Vec<String>) {
        for part in &g.parts {
            let several = part.solutions.len() > 1;
            for (i, sol) in part.solutions.iter().enumerate() {
                let label = (i == 0 || several).then_some(part.label.as_deref()).flatten();
                if label.is_some() || sol.title.is_some() {
                    let mut p = String::from("<w:p><w:pPr><w:pStyle w:val=\"HMGuideHead\"/></w:pPr>");
                    if let Some(l) = label {
                        p.push_str(&run(l, "<w:b/>"));
                    }
                    if let Some(t) = &sol.title {
                        p.push_str(&run(
                            &format!("{}{t}", if label.is_some() { " " } else { "" }),
                            "<w:i/>",
                        ));
                    }
                    p.push_str("</w:p>");
                    out.push(p);
                }
                let notes = sol.rows.iter().any(|r| !r.note.is_empty());
                let points_w: u32 = 964;
                let note_w: u32 = if notes { 2155 } else { 0 };
                let content_w = TEXT_W - points_w - note_w;
                let line = "w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"C7C7C7\"";
                let edge = "w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"";
                let mut t = format!(
                    "<w:tbl><w:tblPr><w:tblW w:w=\"{TEXT_W}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>\
                     <w:tblBorders><w:top {edge}/><w:bottom {edge}/><w:insideH {line}/><w:insideV {line}/></w:tblBorders>\
                     <w:tblCellMar><w:top w:w=\"40\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/>\
                     <w:bottom w:w=\"40\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar>\
                     <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
                     </w:tblPr><w:tblGrid><w:gridCol w:w=\"{content_w}\"/><w:gridCol w:w=\"{points_w}\"/>"
                );
                if notes {
                    let _ = write!(t, "<w:gridCol w:w=\"{note_w}\"/>");
                }
                t.push_str("</w:tblGrid>");
                let cell = |w: u32, top: &str, paras: &str| {
                    format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{top}</w:tcPr>{paras}</w:tc>")
                };
                for row in &sol.rows {
                    let top = if row.unit_break {
                        "<w:tcBorders><w:top w:val=\"single\" w:sz=\"12\" w:space=\"0\" w:color=\"404040\"/></w:tcBorders>"
                    } else {
                        ""
                    };
                    let mut content = Vec::new();
                    self.blocks(&row.content, task, "HMGuideCell", 0, &mut content);
                    let mut note = Vec::new();
                    self.blocks(&row.note, task, "HMGuideNote", 0, &mut note);
                    let para = |v: Vec<String>, style: &str| {
                        if v.is_empty() {
                            format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr></w:p>")
                        } else {
                            v.concat()
                        }
                    };
                    t.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
                    t.push_str(&cell(content_w, top, &para(content, "HMGuideCell")));
                    t.push_str(&cell(
                        points_w,
                        top,
                        &format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMGuidePoints\"/></w:pPr>{}</w:p>",
                            run(&row.points_text, "")
                        ),
                    ));
                    if notes {
                        t.push_str(&cell(note_w, top, &para(note, "HMGuideNote")));
                    }
                    t.push_str("</w:tr>");
                }
                if part.total_points > 0 {
                    let top = "<w:tcBorders><w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/></w:tcBorders>";
                    t.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
                    t.push_str(&cell(
                        content_w,
                        top,
                        &format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMGuidePoints\"/></w:pPr>{}</w:p>",
                            run("Összesen:", "")
                        ),
                    ));
                    t.push_str(&cell(
                        points_w,
                        top,
                        &format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMGuidePoints\"/></w:pPr>{}</w:p>",
                            run(&format!("{} pont", part.total_points), "<w:b/>")
                        ),
                    ));
                    if notes {
                        t.push_str(&cell(
                            note_w,
                            top,
                            "<w:p><w:pPr><w:pStyle w:val=\"HMGuideNote\"/></w:pPr></w:p>",
                        ));
                    }
                    t.push_str("</w:tr>");
                }
                t.push_str("</w:tbl>");
                t.push_str("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>");
                out.push(t);
                for remark in &sol.remarks {
                    self.guide_remark(remark, task, out);
                }
            }
        }
        for note in &g.notes {
            self.guide_remark(note, task, out);
        }
    }

    /// `Megjegyzés: …` (the label goes into the first paragraph).
    fn guide_remark(&mut self, blocks: &[Block], task: &Task, out: &mut Vec<String>) {
        let mut paras = Vec::new();
        self.blocks(blocks, task, "HMGuideRemark", 0, &mut paras);
        if let Some(first) = paras.first_mut()
            && let Some(at) = first.find("</w:pPr>")
        {
            first.insert_str(at + "</w:pPr>".len(), &run("Megjegyzés: ", "<w:i/>"));
        }
        out.extend(paras);
    }

    /// The statement on the student sheet: every sub-part (`a)`, `b)`, `c)`, `d)`, … — even when split across
    /// multiple lists by intervening text/figures) is followed by its answer space, indented to the part's text.
    fn student_body(&mut self, task: &Task, out: &mut Vec<String>) {
        let has_part_answers = task.answers.parts.iter().any(Option::is_some);
        let map = if has_part_answers {
            crate::content::sub_part_map(&task.body)
        } else {
            crate::content::SubPartMap::None
        };
        let last_idx = task.body.len().saturating_sub(1);
        for (i, b) in task.body.iter().enumerate() {
            match b {
                Block::OrderedList { style, start, items } if map.alpha_list_offset(i).is_some() => {
                    let offset = map.alpha_list_offset(i).unwrap_or(0);
                    for (k, item) in items.iter().enumerate() {
                        let n = (*start).max(1) as usize + k;
                        let l = match style {
                            ListStyle::LowerAlpha => format!("{})", alpha_label(n)),
                            ListStyle::Decimal => format!("{n}."),
                        };
                        self.list_item(item, task, "HMBody", 0, &l, *style == ListStyle::LowerAlpha, out);
                        let part_idx = offset + k;
                        if let Some(space) = task.answers.part(part_idx) {
                            self.close_wrap(out);
                            let before = out.len();
                            self.answer(space, PART_INDENT_TW, out);
                            // Solid room before the next sub-part or intervening paragraph.
                            if out.len() > before && (k + 1 < items.len() || i < last_idx) {
                                out.push(PART_GAP_PARA.to_string());
                            }
                        }
                    }
                }
                _ => {
                    self.block(b, task, "HMBody", 0, None, false, out);
                    if let Some(part_idx) = map.paragraph_end_part(i)
                        && let Some(space) = task.answers.part(part_idx)
                    {
                        self.close_wrap(out);
                        let before = out.len();
                        self.answer(space, 0, out);
                        if out.len() > before && i < last_idx {
                            out.push(PART_GAP_PARA.to_string());
                        }
                    }
                }
            }
        }
    }

    /// The student's answer space as editable Word content, indented by `indent` twips (inside a sub-part).
    fn answer(&mut self, space: &AnswerSpace, indent: u32, out: &mut Vec<String>) {
        let ind = if indent > 0 {
            format!("<w:ind w:left=\"{indent}\"/>")
        } else {
            String::new()
        };
        let width_mm = self.column_mm - f64::from(indent) / 56.692_9;
        match space {
            AnswerSpace::None => {}
            AnswerSpace::Choice { label, key } => {
                // The érettségi letter box: a bordered run, the key letter inside on the solution sheet.
                let key = key.as_deref().filter(|_| self.keyed);
                let mut p = format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMShortAnswer\"/>{ind}<w:jc w:val=\"right\"/></w:pPr>"
                );
                p.push_str(&run(
                    &format!(
                        "{}\u{2002}",
                        label.as_deref().unwrap_or("A helyes válasz betűjele:")
                    ),
                    "",
                ));
                p.push_str(&run(
                    &format!("\u{2002}{}\u{2002}", key.unwrap_or("\u{2002}\u{2002}")),
                    "<w:b/><w:bdr w:val=\"single\" w:sz=\"8\" w:space=\"2\" w:color=\"000000\"/>",
                ));
                p.push_str("</w:p>");
                out.push(p);
            }
            AnswerSpace::TrueFalse { count, key } => {
                let key = key.as_deref().filter(|_| self.keyed);
                let n = usize::from(*count);
                let letters = (0..n)
                    .map(|i| {
                        (
                            run(
                                &char::from(b'A' + u8::try_from(i % 26).unwrap_or(0)).to_string(),
                                "<w:b/>",
                            ),
                            false,
                        )
                    })
                    .collect();
                let marks = (0..n)
                    .map(|i| {
                        let k = key.and_then(|k| k.get(i)).copied();
                        let mark = |t: &str, on: bool| {
                            run(t, if on { "<w:b/><w:bdr w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>" } else { "" })
                        };
                        (format!("{}{}{}", mark("\u{2009}I\u{2009}", k == Some(true)), run("\u{2003}", ""), mark("\u{2009}H\u{2009}", k == Some(false))), false)
                    })
                    .collect();
                // 13 mm per statement, narrower when they do not fit the column (two columns: 81 mm).
                let cell = ((width_mm - 4.0) / n.max(1) as f64).clamp(6.0, 13.0);
                out.push(plain_table(
                    &vec![mm_to_twips(cell); n],
                    vec![letters, marks],
                    None,
                ));
            }
            AnswerSpace::Table {
                header_row,
                header_col,
                cells,
            } => {
                let cols = cells.first().map_or(0, Vec::len);
                let mut rows = Vec::new();
                for (r, row) in cells.iter().enumerate() {
                    let mut out_row = Vec::new();
                    for (c, cell) in row.iter().enumerate() {
                        let hdr = (*header_row && r == 0) || (*header_col && c == 0);
                        let content = match (&cell.given, &cell.key) {
                            (Some(g), _) => self.omml(g, false),
                            (None, Some(k)) if self.keyed => self.omml(k, false),
                            _ => String::new(),
                        };
                        out_row.push((content, hdr));
                    }
                    rows.push(out_row);
                }
                let cell_w = mm_to_twips(((width_mm - 4.0) / cols.max(1) as f64).clamp(6.0, 24.0));
                out.push(plain_table(&vec![cell_w; cols], rows, Some(510)));
            }
            AnswerSpace::BoxPlotTemplate { min, max, step, key } => {
                let key = key.as_deref().filter(|_| self.keyed);
                let labels = [
                    "Minimum",
                    "Alsó kvartilis",
                    "Medián",
                    "Felső kvartilis",
                    "Maximum",
                ]
                .iter()
                .map(|l| (run(l, "<w:sz w:val=\"19\"/>"), false))
                .collect();
                let values = (0..5)
                    .map(|i| {
                        (
                            key.map_or_else(String::new, |k| run(&answer::hu_number(k[i]), "")),
                            false,
                        )
                    })
                    .collect();
                let cell = ((width_mm - 4.0) / 5.0).min(25.0);
                out.push(plain_table(
                    &[mm_to_twips(cell); 5],
                    vec![labels, values],
                    Some(510),
                ));
                let (svg, w, h) = answer::box_plot_svg(*min, *max, *step, key, width_mm.min(150.0));
                let drawing = self.answer_image(svg, w, h);
                out.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMAnswerImage\"/>{ind}</w:pPr>{drawing}</w:p>"
                ));
            }
            AnswerSpace::Figure {
                spec,
                solution_spec,
                width_mm: fig_w,
            } => {
                let spec = match (self.keyed, solution_spec) {
                    (true, Some(sol)) => sol,
                    _ => spec,
                };
                match answer::figure_svg(self.engines.render_diagram, spec, *fig_w, width_mm) {
                    Some((svg, w, h)) => {
                        let drawing = self.answer_image(svg, w, h);
                        self.answer_label(&ind, out);
                        out.push(format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"HMAnswerImage\"/>{ind}</w:pPr>{drawing}</w:p>"
                        ));
                    }
                    None => self.answer(&AnswerSpace::Blank { height_mm: 40 }, indent, out),
                }
            }
            AnswerSpace::Lines { count } => {
                // Same look as the PDF: the first line has a little room above it.
                for k in 0..*count {
                    let before = if k == 0 {
                        "<w:spacing w:before=\"120\"/>"
                    } else {
                        ""
                    };
                    out.push(format!(
                        "<w:p><w:pPr><w:pStyle w:val=\"HMAnswerLine\"/>{before}{ind}</w:pPr></w:p>"
                    ));
                }
            }
            AnswerSpace::Blank { height_mm } => {
                let tw = mm_to_twips(f64::from(*height_mm)).min(31_680);
                out.push(format!(
                    "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{tw}\" w:lineRule=\"exact\"/></w:pPr></w:p>"
                ));
            }
            AnswerSpace::Grid { height_mm } => {
                let (svg, w, h) = answer::grid_svg(answer::grid_width_mm(width_mm), f64::from(*height_mm));
                let drawing = self.answer_image(svg, w, h);
                out.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMAnswerImage\"/>{ind}<w:jc w:val=\"left\"/></w:pPr>{drawing}</w:p>"
                ));
            }
            AnswerSpace::Coordinate {
                x_min,
                x_max,
                y_min,
                y_max,
            } => {
                let (svg, w, h) = answer::coordinate_svg(*x_min, *x_max, *y_min, *y_max, width_mm);
                let drawing = self.answer_image(svg, w, h);
                self.answer_label(&ind, out);
                out.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMAnswerImage\"/>{ind}</w:pPr>{drawing}</w:p>"
                ));
            }
            AnswerSpace::ValueTable {
                header,
                values,
                row_label,
            } => out.push(self.value_table(header, values, row_label)),
            AnswerSpace::ShortAnswer { unit, label, boxed } => {
                // Boxed: the érettségi result frame as a paragraph border around the same right-aligned line.
                let frame = if *boxed {
                    "<w:pBdr><w:top w:val=\"single\" w:sz=\"6\" w:space=\"6\" w:color=\"000000\"/>\
                     <w:left w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"000000\"/>\
                     <w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"000000\"/>\
                     <w:right w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"000000\"/></w:pBdr>"
                } else {
                    ""
                };
                let mut p = format!("<w:p><w:pPr><w:pStyle w:val=\"HMShortAnswer\"/>{ind}{frame}</w:pPr>");
                p.push_str(&run(&format!("{} ", label.as_deref().unwrap_or("Válasz:")), ""));
                p.push_str("<w:r><w:tab/></w:r>");
                if let Some(u) = unit {
                    p.push_str(&run(&format!(" {u}"), ""));
                }
                p.push_str("</w:p>");
                out.push(p);
            }
        }
    }

    /// The solution sheet's filled answer spaces (ADR-027): a label, then every keyed space with its sub-part letter.
    /// A grey "Válasz:" over a drawn work area (number line, coordinate system) on the student sheet, so it does not
    /// read as part of the task's own figure above it. The solution sheet has its own heading instead.
    fn answer_label(&self, ind: &str, out: &mut Vec<String>) {
        if self.keyed {
            return;
        }
        out.push(format!(
            "<w:p><w:pPr><w:pStyle w:val=\"HMBody\"/><w:keepNext/><w:spacing w:before=\"120\" w:after=\"40\"/>{ind}</w:pPr>{}</w:p>",
            run("Válasz:", "<w:color w:val=\"404040\"/>")
        ));
    }

    fn answer_keys(&mut self, task: &Task, out: &mut Vec<String>) {
        let keyed: Vec<(Option<usize>, &AnswerSpace)> = task
            .answers
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|s| (Some(i), s)))
            .chain(task.answers.end.iter().map(|s| (None, s)))
            .filter(|(_, s)| s.has_key())
            .collect();
        if keyed.is_empty() {
            return;
        }
        out.push(format!(
            "<w:p><w:pPr><w:pStyle w:val=\"HMSolutionLabel\"/></w:pPr>{}</w:p>",
            run("Kitöltött válaszhelyek", "")
        ));
        self.keyed = true;
        for (part, space) in keyed {
            if let Some(p) = part {
                let label = format!("{})", alpha_label(p + 1));
                out.push(format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"HMBody\"/><w:keepNext/></w:pPr>{}</w:p>",
                    run(&label, "<w:b/>")
                ));
            }
            self.answer(space, 0, out);
        }
        self.keyed = false;
    }

    /// A generated SVG answer area (grid / coordinate system) as a 300 DPI PNG plus the vector original.
    fn answer_image(&mut self, svg: String, width_mm: f64, height_mm: f64) -> String {
        let fig = ResolvedFigure {
            data: FigureData::Svg {
                svg,
                width: width_mm,
                height: height_mm,
            },
            width_mm,
            alt: String::new(),
        };
        self.figure(&fig, Some(width_mm))
    }

    /// Értéktáblázat as a real Word table: first row given (math), second row empty and tall enough to write in.
    fn value_table(&mut self, header: &str, values: &[String], row_label: &str) -> String {
        let n = values.len();
        let first_w: u32 = 1100;
        let cell_mm = ((self.column_mm - 22.0) / n.max(1) as f64).clamp(8.0, 18.0);
        let cell_w = mm_to_twips(cell_mm);
        let total = first_w + cell_w * u32::try_from(n).unwrap_or(0);
        let border = "<w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:left w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:right w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:insideH w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:insideV w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>";
        let mut t = format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/><w:jc w:val=\"center\"/>\
             <w:tblLayout w:type=\"fixed\"/><w:tblBorders>{border}</w:tblBorders>\
             <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid><w:gridCol w:w=\"{first_w}\"/>"
        );
        for _ in 0..n {
            let _ = write!(t, "<w:gridCol w:w=\"{cell_w}\"/>");
        }
        t.push_str("</w:tblGrid>");
        let cell = |w: u32, content: &str| {
            format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:vAlign w:val=\"center\"/></w:tcPr>\
                 <w:p><w:pPr><w:pStyle w:val=\"HMTableCell\"/><w:keepNext/></w:pPr>{content}</w:p></w:tc>"
            )
        };
        t.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
        let m = self.omml(header, false);
        t.push_str(&cell(first_w, &m));
        for v in values {
            let m = self.omml(v, false);
            t.push_str(&cell(cell_w, &m));
        }
        t.push_str(
            "</w:tr><w:tr><w:trPr><w:cantSplit/><w:trHeight w:val=\"510\" w:hRule=\"atLeast\"/></w:trPr>",
        );
        let m = self.omml(row_label, false);
        t.push_str(&cell(first_w, &m));
        for _ in 0..n {
            t.push_str(&cell(cell_w, ""));
        }
        t.push_str("</w:tr></w:tbl>");
        // Word needs a paragraph after a table that ends a cell/section; it also gives the space below the table.
        t.push_str("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>");
        t
    }

    /// Teacher-authored table (`Block::Table`) as a native Word table with OMML formulas inside cells.
    fn doc_table(&mut self, rows: &[TableRow], task: &Task, indent: u32, out: &mut Vec<String>) {
        self.nest += 1;
        self.doc_table_inner(rows, task, indent, out);
        self.nest -= 1;
    }

    fn doc_table_inner(&mut self, rows: &[TableRow], task: &Task, indent: u32, out: &mut Vec<String>) {
        let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let avail = TEXT_W.saturating_sub(indent).max(2000);
        let col_w = avail / u32::try_from(cols).unwrap_or(1).max(1);
        let total = col_w * u32::try_from(cols).unwrap_or(1);
        let border = "<w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:left w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:right w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>\
            <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
            <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>";
        let tbl_ind = if indent > 0 {
            format!("<w:tblInd w:w=\"{indent}\" w:type=\"dxa\"/>")
        } else {
            String::new()
        };
        let mut t = format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/>{tbl_ind}\
             <w:tblLayout w:type=\"fixed\"/><w:tblBorders>{border}</w:tblBorders>\
             <w:tblCellMar><w:top w:w=\"60\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/>\
             <w:bottom w:w=\"60\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar>\
             <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid>"
        );
        for _ in 0..cols {
            let _ = write!(t, "<w:gridCol w:w=\"{col_w}\"/>");
        }
        t.push_str("</w:tblGrid>");
        for row in rows {
            t.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for c in 0..cols {
                let cell = row.cells.get(c);
                let is_header = cell.is_some_and(|x| x.header);
                let shd = if is_header {
                    "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F0F0F0\"/>"
                } else {
                    ""
                };
                let mut cell_paras = Vec::new();
                if let Some(cell) = cell {
                    for b in &cell.content {
                        match b {
                            Block::Paragraph(inlines) => {
                                let mut p =
                                    String::from("<w:p><w:pPr><w:pStyle w:val=\"HMGuideCell\"/></w:pPr>");
                                for i in inlines {
                                    if is_header {
                                        if let Inline::Text {
                                            text,
                                            italic,
                                            underline,
                                            ..
                                        } = i
                                        {
                                            let mut rpr = String::from("<w:b/>");
                                            if *italic {
                                                rpr.push_str("<w:i/>");
                                            }
                                            if *underline {
                                                rpr.push_str("<w:u w:val=\"single\"/>");
                                            }
                                            p.push_str(&run(text, &rpr));
                                        } else {
                                            self.inline(i, &mut p);
                                        }
                                    } else {
                                        self.inline(i, &mut p);
                                    }
                                }
                                p.push_str("</w:p>");
                                cell_paras.push(p);
                            }
                            other => self.block(other, task, "HMGuideCell", 0, None, false, &mut cell_paras),
                        }
                    }
                }
                if cell_paras.is_empty() {
                    cell_paras.push("<w:p><w:pPr><w:pStyle w:val=\"HMGuideCell\"/></w:pPr></w:p>".into());
                }
                let _ = write!(
                    t,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/>{shd}<w:vAlign w:val=\"center\"/></w:tcPr>{}</w:tc>",
                    cell_paras.concat()
                );
            }
            t.push_str("</w:tr>");
        }
        t.push_str("</w:tbl>");
        t.push_str("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>");
        out.push(t);
    }

    fn blocks(&mut self, blocks: &[Block], task: &Task, style: &str, indent: u32, out: &mut Vec<String>) {
        for b in blocks {
            self.block(b, task, style, indent, None, false, out);
        }
    }

    /// Writes one block. `label` = list label for the first paragraph of a list item (`a)`, `1.`, `•`).
    #[allow(clippy::too_many_arguments)]
    fn block(
        &mut self,
        b: &Block,
        task: &Task,
        style: &str,
        indent: u32,
        label: Option<&str>,
        bold_label: bool,
        out: &mut Vec<String>,
    ) {
        let hanging = if label.is_some() { 360 } else { 0 };
        let para = Para {
            style: Some(style),
            keep_lines: true,
            indent_left: indent,
            hanging,
            ..Para::default()
        };
        let lrpr = if bold_label { "<w:b/>" } else { "" };
        match b {
            Block::Paragraph(inlines) => {
                let mut p = para.open();
                if let Some(l) = label {
                    p.push_str(&run(l, lrpr));
                    p.push_str("<w:r><w:tab/></w:r>");
                }
                for i in inlines {
                    self.inline(i, &mut p);
                }
                p.push_str("</w:p>");
                out.push(p);
            }
            Block::MathDisplay { latex } => {
                // Only task-level blocks end a region (as `wrap_units` in the PDF).
                if self.nest == 0 {
                    self.close_wrap(out);
                }
                if let Some(l) = label {
                    // A list item starting with display math: label on its own line.
                    out.push(format!("{}{}</w:p>", para.open(), run(l, lrpr)));
                }
                let math = self.omml(latex, true);
                let p = Para {
                    style: Some(style),
                    keep_lines: true,
                    indent_left: indent,
                    ..Para::default()
                };
                out.push(format!("{}{math}</w:p>", p.open()));
            }
            Block::OrderedList {
                style: ls,
                start,
                items,
            } => {
                for (k, item) in items.iter().enumerate() {
                    let n = (*start).max(1) as usize + k;
                    let l = match ls {
                        ListStyle::LowerAlpha => format!("{})", alpha_label(n)),
                        ListStyle::Decimal => format!("{n}."),
                    };
                    self.list_item(item, task, style, indent, &l, *ls == ListStyle::LowerAlpha, out);
                }
            }
            Block::BulletList { items } => {
                for item in items {
                    self.list_item(item, task, style, indent, "•", false, out);
                }
            }
            Block::Figure {
                ref_id,
                width_mm,
                align,
                caption,
                wrap,
            } => {
                // Only task-level blocks end a region (as `wrap_units` in the PDF).
                if self.nest == 0 {
                    self.close_wrap(out);
                }
                if let Some(fig) = task.figures.get(ref_id) {
                    let width = width_mm
                        .filter(|w| w.is_finite() && *w >= 5.0)
                        .unwrap_or(fig.width_mm)
                        .min(self.column_mm);
                    let fits = width + WRAP_MIN_TEXT_MM + WRAP_GAP_MM
                        <= self.column_mm - f64::from(indent) / 56.692_9;
                    if *wrap && *align != FigureAlign::Center && fits && self.nest == 0 {
                        self.wrapped_figure(fig, width, *align, caption, indent, out);
                        return;
                    }
                    let jc = match align {
                        FigureAlign::Left => Some("left"),
                        FigureAlign::Center => Some("center"),
                        FigureAlign::Right => Some("right"),
                    };
                    let has_caption = !hm_math_core::doc::caption_is_blank(caption);
                    let p = Para {
                        style: Some("HMFigure"),
                        keep_next: has_caption,
                        indent_left: indent,
                        align: jc,
                        ..Para::default()
                    };
                    let drawing = self.figure(fig, *width_mm);
                    out.push(format!("{}{drawing}</w:p>", p.open()));
                    if has_caption {
                        let cap = Para {
                            style: Some("HMFigure"),
                            indent_left: indent,
                            align: Some("center"),
                            ..Para::default()
                        };
                        let mut c = cap.open();
                        self.caption_runs(caption, &mut c);
                        c.push_str("</w:p>");
                        out.push(c);
                    }
                }
            }
            Block::FigureRow { items, gap_mm } => {
                // Only task-level blocks end a region (as `wrap_units` in the PDF).
                if self.nest == 0 {
                    self.close_wrap(out);
                }
                self.figure_row(items, *gap_mm, task, indent, out);
            }
            Block::Table { rows } => {
                self.doc_table(rows, task, indent, out);
            }
        }
    }

    /// A wrapped figure (ADR-026 §5): without a caption a floating picture with square wrap, anchored in the next
    /// paragraph (see [`merge_anchors`]); with a caption a floating borderless one-cell table (picture + caption),
    /// which Word wraps the same way. The following text flows beside it on the other side.
    fn wrapped_figure(
        &mut self,
        fig: &ResolvedFigure,
        width: f64,
        align: FigureAlign,
        caption: &[Inline],
        indent: u32,
        out: &mut Vec<String>,
    ) {
        let side = if align == FigureAlign::Left {
            "left"
        } else {
            "right"
        };
        let gap = mm_to_twips(WRAP_GAP_MM);
        if hm_math_core::doc::caption_is_blank(caption) {
            let inline = self.figure(fig, Some(width));
            let anchor = inline_to_anchor(&inline, side, mm_to_emu(WRAP_GAP_MM), self.drawing_id);
            let fallback = Para {
                style: Some("HMFigure"),
                indent_left: indent,
                align: Some(side),
                ..Para::default()
            };
            out.push(format!(
                "{ANCHOR_MARK}{anchor}{ANCHOR_MARK}{}{inline}</w:p>",
                fallback.open()
            ));
            self.wrap_open = true;
            return;
        }
        let w = mm_to_twips(width);
        let (from_l, from_r) = if side == "right" { (gap, 0) } else { (0, gap) };
        let drawing = self.figure(fig, Some(width));
        let img = Para {
            style: Some("HMFigure"),
            keep_next: true,
            align: Some("center"),
            ..Para::default()
        };
        let cap = Para {
            style: Some("HMFigure"),
            align: Some("center"),
            ..Para::default()
        };
        let mut c = cap.open();
        self.caption_runs(caption, &mut c);
        c.push_str("</w:p>");
        out.push(format!(
            "<w:tbl><w:tblPr><w:tblpPr w:leftFromText=\"{from_l}\" w:rightFromText=\"{from_r}\" w:bottomFromText=\"{gap}\" \
             w:vertAnchor=\"text\" w:horzAnchor=\"margin\" w:tblpXSpec=\"{side}\" w:tblpY=\"1\"/>\
             <w:tblOverlap w:val=\"never\"/><w:tblW w:w=\"{w}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>\
             <w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar>\
             <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid><w:gridCol w:w=\"{w}\"/></w:tblGrid><w:tr><w:trPr><w:cantSplit/></w:trPr>\
             <w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{}{drawing}</w:p>{c}</w:tc></w:tr></w:tbl>",
            img.open()
        ));
        self.wrap_open = true;
    }

    /// Ends a wrap region: what follows starts below the floating figure (Word's "clear all" line break at the end
    /// of the last paragraph beside it). A wrapped figure with nothing after it prints as an ordinary figure.
    fn close_wrap(&mut self, out: &mut Vec<String>) {
        if !std::mem::take(&mut self.wrap_open) {
            return;
        }
        let Some(last) = out.pop() else { return };
        if let Some(rest) = last.strip_prefix(ANCHOR_MARK) {
            out.push(rest.split_once(ANCHOR_MARK).map_or(rest, |(_, f)| f).to_string());
            return;
        }
        let mut last = last;
        if last.ends_with("</w:p>") {
            last.insert_str(last.len() - "</w:p>".len(), WRAP_CLEAR);
            out.push(last);
        } else {
            out.push(last);
            out.push(format!("<w:p>{WRAP_CLEAR}</w:p>"));
        }
    }

    /// Caption runs: 9 pt, math through the normal OMML path.
    fn caption_runs(&mut self, caption: &[Inline], p: &mut String) {
        for i in caption {
            match i {
                Inline::Text {
                    text,
                    bold,
                    italic,
                    underline,
                } => {
                    let mut rpr = String::new();
                    if *bold {
                        rpr.push_str("<w:b/>");
                    }
                    if *italic {
                        rpr.push_str("<w:i/>");
                    }
                    if *underline {
                        rpr.push_str("<w:u w:val=\"single\"/>");
                    }
                    rpr.push_str("<w:sz w:val=\"18\"/>");
                    p.push_str(&run(text, &rpr));
                }
                other => self.inline(other, p),
            }
        }
    }

    /// Figure row (ADR-028): a borderless fixed-layout table, one cell per figure (image paragraph + caption
    /// paragraph); up to 4 per table row, 5–6 wrap to 3 columns.
    fn figure_row(
        &mut self,
        items: &[FigureItem],
        gap_mm: Option<f64>,
        task: &Task,
        indent: u32,
        out: &mut Vec<String>,
    ) {
        if items.is_empty() {
            return;
        }
        let n = items.len();
        let cols = if n <= 4 { n } else { 3 };
        let gap = gap_mm
            .filter(|g| g.is_finite() && (0.0..=30.0).contains(g))
            .unwrap_or(4.0);
        let avail = TEXT_W.saturating_sub(indent).max(2000);
        let gap_tw = mm_to_twips(gap);
        let col_w = (avail / u32::try_from(cols).unwrap_or(1).max(1)).max(500);
        let total = col_w * u32::try_from(cols).unwrap_or(1);
        let cell_mm = (f64::from(col_w.saturating_sub(gap_tw)) / 56.692_9)
            .max(10.0)
            .min(self.column_mm);
        let tbl_ind = if indent > 0 {
            format!("<w:tblInd w:w=\"{indent}\" w:type=\"dxa\"/>")
        } else {
            String::new()
        };
        let half = gap_tw / 2;
        let mut t = format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/>{tbl_ind}\
             <w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/>\
             <w:left w:w=\"{half}\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/>\
             <w:right w:w=\"{half}\" w:type=\"dxa\"/></w:tblCellMar>\
             <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid>"
        );
        for _ in 0..cols {
            let _ = write!(t, "<w:gridCol w:w=\"{col_w}\"/>");
        }
        t.push_str("</w:tblGrid>");
        for chunk in items.chunks(cols) {
            t.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for c in 0..cols {
                let _ = write!(
                    t,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/></w:tcPr>"
                );
                let mut paras = String::new();
                if let Some(it) = chunk.get(c)
                    && let Some(fig) = task.figures.get(&it.ref_id)
                {
                    let has_caption = !hm_math_core::doc::caption_is_blank(&it.caption);
                    let p = Para {
                        style: Some("HMFigure"),
                        keep_next: has_caption,
                        align: Some("center"),
                        ..Para::default()
                    };
                    let drawing = self.figure(fig, Some(cell_mm));
                    let _ = write!(paras, "{}{drawing}</w:p>", p.open());
                    if has_caption {
                        let cap = Para {
                            style: Some("HMFigure"),
                            align: Some("center"),
                            ..Para::default()
                        };
                        let mut cp = cap.open();
                        self.caption_runs(&it.caption, &mut cp);
                        cp.push_str("</w:p>");
                        paras.push_str(&cp);
                    }
                }
                if paras.is_empty() {
                    paras.push_str("<w:p><w:pPr><w:pStyle w:val=\"HMFigure\"/></w:pPr></w:p>");
                }
                t.push_str(&paras);
                t.push_str("</w:tc>");
            }
            t.push_str("</w:tr>");
        }
        t.push_str("</w:tbl>");
        out.push(t);
        // A paragraph must follow a table in Word; a thin spacer keeps following text off the figures.
        out.push("<w:p><w:pPr><w:pStyle w:val=\"HMFigure\"/><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p>".into());
    }

    #[allow(clippy::too_many_arguments)]
    fn list_item(
        &mut self,
        item: &[Block],
        task: &Task,
        style: &str,
        indent: u32,
        label: &str,
        bold_label: bool,
        out: &mut Vec<String>,
    ) {
        self.nest += 1;
        self.list_item_inner(item, task, style, indent, label, bold_label, out);
        self.nest -= 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn list_item_inner(
        &mut self,
        item: &[Block],
        task: &Task,
        style: &str,
        indent: u32,
        label: &str,
        bold_label: bool,
        out: &mut Vec<String>,
    ) {
        let inner = indent + 360;
        let lrpr = if bold_label { "<w:b/>" } else { "" };
        for (j, b) in item.iter().enumerate() {
            let l = (j == 0).then_some(label);
            if let (
                Some(l),
                Block::OrderedList { .. }
                | Block::BulletList { .. }
                | Block::Figure { .. }
                | Block::FigureRow { .. }
                | Block::Table { .. },
            ) = (l, b)
            {
                out.push(format!(
                    "{}{}</w:p>",
                    Para {
                        style: Some(style),
                        indent_left: inner,
                        hanging: 360,
                        ..Para::default()
                    }
                    .open(),
                    run(l, lrpr)
                ));
                self.block(b, task, style, inner, None, false, out);
            } else {
                self.block(b, task, style, inner, l, bold_label, out);
            }
        }
        if item.is_empty() {
            out.push(format!(
                "{}{}</w:p>",
                Para {
                    style: Some(style),
                    indent_left: inner,
                    hanging: 360,
                    ..Para::default()
                }
                .open(),
                run(label, lrpr)
            ));
        }
    }

    fn inline(&mut self, i: &Inline, p: &mut String) {
        match i {
            Inline::Text {
                text,
                bold,
                italic,
                underline,
            } => {
                let mut rpr = String::new();
                if *bold {
                    rpr.push_str("<w:b/>");
                }
                if *italic {
                    rpr.push_str("<w:i/>");
                }
                if *underline {
                    rpr.push_str("<w:u w:val=\"single\"/>");
                }
                p.push_str(&run(text, &rpr));
            }
            Inline::Math { latex } => {
                let m = self.omml(latex, false);
                p.push_str(&m);
            }
            Inline::HardBreak => p.push_str("<w:r><w:br/></w:r>"),
        }
    }

    /// OMML from math-core, verified to be a well-formed `m:oMath` / `m:oMathPara` fragment; otherwise a plain
    /// (still editable) equation run + warning.
    fn omml(&mut self, latex: &str, display: bool) -> String {
        let xml = (self.engines.to_omml)(latex, display);
        let xml = xml.trim();
        let expected = if display { "oMathPara" } else { "oMath" };
        if omml_is_valid(xml, expected) {
            return xml.to_string();
        }
        // Inline OMML handed back for a display formula is acceptable: wrap it.
        if display && omml_is_valid(xml, "oMath") {
            return format!("<m:oMathPara>{xml}</m:oMathPara>");
        }
        self.warn(
            WarningCode::MathFallback,
            format!("to_omml produced invalid OMML for {latex:?}"),
        );
        let plain = (self.engines.to_plain_text)(latex);
        let inner = format!(
            "<m:oMath><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>{}</m:t></m:r></m:oMath>",
            escape(plain.trim())
        );
        if display {
            format!("<m:oMathPara>{inner}</m:oMathPara>")
        } else {
            inner
        }
    }

    fn figure(&mut self, fig: &ResolvedFigure, width_override: Option<f64>) -> String {
        let width = width_override
            .filter(|w| w.is_finite() && *w >= 5.0)
            .unwrap_or(fig.width_mm)
            .min(self.column_mm);
        let height = width * fig.aspect();
        let index = self.media.len() + 1;
        match &fig.data {
            FigureData::Svg { svg, .. } => {
                let Some((png, _, _)) = images::rasterize_svg(svg.as_bytes(), width, DOCX_RASTER_DPI) else {
                    self.warn(
                        WarningCode::FigureUnavailable,
                        "SVG could not be rasterized".into(),
                    );
                    return placeholder_run();
                };
                let png_rel = self.add_media(format!("image{index}.png"), png);
                let svg_rel = self.add_media(format!("image{index}.svg"), svg.clone().into_bytes());
                self.drawing(&png_rel, Some(&svg_rel), width, height, &fig.alt)
            }
            FigureData::Raster { bytes, kind, .. } => {
                let ext = match kind {
                    ImageKind::Jpeg => "jpeg",
                    ImageKind::Png | ImageKind::Svg => kind.extension(),
                };
                let rel = self.add_media(format!("image{index}.{ext}"), bytes.clone());
                self.drawing(&rel, None, width, height, &fig.alt)
            }
            FigureData::Placeholder => placeholder_run(),
        }
    }

    fn add_media(&mut self, name: String, bytes: Vec<u8>) -> String {
        let rid = format!("rIdImg{}", self.rels.len() + 1);
        self.rels.push((rid.clone(), format!("media/{name}")));
        self.media.push(Media {
            path: format!("word/media/{name}"),
            bytes,
        });
        rid
    }

    fn drawing(
        &mut self,
        rid: &str,
        svg_rid: Option<&str>,
        width_mm: f64,
        height_mm: f64,
        alt: &str,
    ) -> String {
        self.drawing_id += 1;
        let id = self.drawing_id;
        let (cx, cy) = (mm_to_emu(width_mm), mm_to_emu(height_mm));
        let ext = svg_rid
            .map(|s| {
                format!(
                    "<a:extLst><a:ext uri=\"{SVG_EXT_URI}\"><asvg:svgBlip xmlns:asvg=\"{NS_ASVG}\" r:embed=\"{s}\"/></a:ext></a:extLst>"
                )
            })
            .unwrap_or_default();
        let alt = escape(alt);
        format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
             <wp:docPr id=\"{id}\" name=\"Ábra {id}\" descr=\"{alt}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"{NS_PIC}\"><pic:pic>\
             <pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Ábra {id}\" descr=\"{alt}\"/><pic:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></pic:cNvPicPr></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{rid}\">{ext}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
             </pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        )
    }

    fn final_section(&mut self, sheet: &Sheet) {
        let cols = if sheet.two_columns { 2 } else { 1 };
        let _ = write!(
            self.body,
            "<w:sectPr>{}</w:sectPr>",
            section_props(cols, sheet.style.page_numbers, sheet.two_columns)
        );
    }
}

/// Narrowest text column beside a wrapped figure and the gap to it (ADR-026, same as the PDF).
const WRAP_MIN_TEXT_MM: f64 = 60.0;
const WRAP_GAP_MM: f64 = 4.0;

/// A line break that moves what follows below every floating object.
const WRAP_CLEAR: &str = "<w:r><w:br w:type=\"textWrapping\" w:clear=\"all\"/></w:r>";

/// Marks a wrapped figure's entry: `MARK anchor-run MARK fallback-paragraph` (resolved by [`merge_anchors`]).
const ANCHOR_MARK: &str = "\u{1}hm-anchor\u{1}";

/// Turns an inline picture run into a floating one (`wp:anchor`, square wrap, text on the other side). A placeholder
/// run (no drawing) stays as it is.
fn inline_to_anchor(inline: &str, side: &str, gap_emu: u64, id: u32) -> String {
    let Some(start) = inline.find("<wp:inline") else {
        return inline.to_string();
    };
    let Some(open_end) = inline[start..].find('>').map(|e| start + e + 1) else {
        return inline.to_string();
    };
    let Some(ext_end) = inline.find("<wp:docPr") else {
        return inline.to_string();
    };
    // `<wp:extent …/><wp:effectExtent …/>` between the opening tag and `docPr`.
    let extents = &inline[open_end..ext_end];
    let text_side = if side == "right" { "left" } else { "right" };
    let (dist_l, dist_r) = if side == "right" {
        (gap_emu, 0)
    } else {
        (0, gap_emu)
    };
    let head = format!(
        "<wp:anchor distT=\"0\" distB=\"{gap_emu}\" distL=\"{dist_l}\" distR=\"{dist_r}\" simplePos=\"0\" \
         relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"0\">\
         <wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\"><wp:align>{side}</wp:align></wp:positionH>\
         <wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>0</wp:posOffset></wp:positionV>\
         {extents}<wp:wrapSquare wrapText=\"{text_side}\"/>",
        251_658_240 + id
    );
    format!(
        "{}{head}{}",
        &inline[..start],
        inline[ext_end..].replace("</wp:inline>", "</wp:anchor>")
    )
}

/// Resolves wrapped-figure entries: the floating picture goes into the paragraph that follows it, so the text of
/// that paragraph and the next ones flows beside it. With no paragraph after it (end of the task, or a table follows)
/// it prints as an ordinary figure paragraph instead.
fn merge_anchors(paras: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(paras.len());
    let mut pending: Option<(String, String)> = None;
    for p in paras {
        if let Some(rest) = p.strip_prefix(ANCHOR_MARK) {
            if let Some((_, fallback)) = pending.take() {
                out.push(fallback);
            }
            let (anchor, fallback) = rest.split_once(ANCHOR_MARK).unwrap_or((rest, ""));
            pending = Some((anchor.to_string(), fallback.to_string()));
            continue;
        }
        match pending.take() {
            Some((anchor, _)) if p.starts_with("<w:p>") || p.starts_with("<w:p ") => {
                let at = match (p.find("</w:pPr>"), p.find("<w:r")) {
                    (Some(e), Some(r)) if e < r => e + "</w:pPr>".len(),
                    (Some(e), None) => e + "</w:pPr>".len(),
                    _ => p.find('>').map_or(0, |e| e + 1),
                };
                let mut p = p;
                p.insert_str(at, &anchor);
                out.push(p);
            }
            Some((_, fallback)) => {
                out.push(fallback);
                out.push(p);
            }
            None => out.push(p),
        }
    }
    if let Some((_, fallback)) = pending {
        out.push(fallback);
    }
    out
}

fn placeholder_run() -> String {
    run("(ábra helye)", "<w:i/><w:color w:val=\"404040\"/>")
}

/// Millimetres → twips (1/20 pt), rounded.
/// A centred, fully ruled Word table of fixed column widths; each cell is (paragraph content, header?). Header cells
/// are shaded (formulas keep their own run style); `min_h` (twips) gives blank rows room to write in. A thin paragraph follows, as Word needs one.
fn plain_table(widths: &[u32], rows: Vec<Vec<(String, bool)>>, min_h: Option<u32>) -> String {
    let total: u32 = widths.iter().sum();
    let line =
        |side: &str| format!("<w:{side} w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"000000\"/>");
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|s| line(s))
        .collect();
    let mut t = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/><w:jc w:val=\"center\"/>\
         <w:tblLayout w:type=\"fixed\"/><w:tblBorders>{borders}</w:tblBorders>\
         <w:tblLook w:val=\"0000\" w:firstRow=\"0\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
         </w:tblPr><w:tblGrid>"
    );
    for w in widths {
        let _ = write!(t, "<w:gridCol w:w=\"{w}\"/>");
    }
    t.push_str("</w:tblGrid>");
    for row in rows {
        t.push_str("<w:tr><w:trPr><w:cantSplit/>");
        if let Some(h) = min_h {
            let _ = write!(t, "<w:trHeight w:val=\"{h}\" w:hRule=\"atLeast\"/>");
        }
        t.push_str("</w:trPr>");
        for (i, (content, hdr)) in row.into_iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(0);
            let shd = if hdr {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EFEFEF\"/>"
            } else {
                ""
            };
            let _ = write!(
                t,
                "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{shd}<w:vAlign w:val=\"center\"/></w:tcPr>\
                 <w:p><w:pPr><w:pStyle w:val=\"HMTableCell\"/><w:keepNext/></w:pPr>{content}</w:p></w:tc>"
            );
        }
        t.push_str("</w:tr>");
    }
    t.push_str("</w:tbl><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>");
    t
}

/// Word joins two tables that touch into one (a captioned wrapped figure is a floating table; a table right after it
/// would merge into it): a thin empty paragraph between them keeps both.
fn separate_tables(paras: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(paras.len());
    for p in paras {
        if p.starts_with("<w:tbl>")
            && out
                .last()
                .is_some_and(|prev| prev.trim_end().ends_with("</w:tbl>"))
        {
            out.push(TABLE_SPACER_PARA.to_string());
        }
        out.push(p);
    }
    out
}

const TABLE_SPACER_PARA: &str =
    "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>";

fn mm_to_twips(mm: f64) -> u32 {
    let v = (mm * 1440.0 / 25.4).round();
    if v.is_finite() && v >= 0.0 {
        // Bounded by the page size in practice.
        v.min(1.0e6) as u32
    } else {
        0
    }
}

/// `a`, `b`, … `z`, `aa`, …
/// Indent of a sub-part's text (twips): answer spaces inside a part line up with it (ADR-019).
const PART_INDENT_TW: u32 = 360;
/// Room after a part's answer space, before the next part.
const PART_GAP_PARA: &str =
    "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"220\" w:lineRule=\"exact\"/></w:pPr></w:p>";

pub(crate) fn alpha_label(n: usize) -> String {
    let mut n = n.max(1);
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8_lossy(&s).into_owned()
}

fn section_props(cols: u32, footer: bool, continuous: bool) -> String {
    let mut s = String::new();
    if footer {
        s.push_str("<w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/>");
    }
    if continuous {
        s.push_str("<w:type w:val=\"continuous\"/>");
    }
    let _ = write!(
        s,
        "<w:pgSz w:w=\"{PAGE_W}\" w:h=\"{PAGE_H}\"/>\
         <w:pgMar w:top=\"{MARGIN}\" w:right=\"{MARGIN}\" w:bottom=\"{MARGIN}\" w:left=\"{MARGIN}\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/>\
         <w:cols w:num=\"{cols}\" w:space=\"{COL_GAP}\"/>"
    );
    s
}

/// Parses `xml` (with the namespaces the document declares) and checks the root is `m:<expected>`.
fn omml_is_valid(xml: &str, expected: &str) -> bool {
    if xml.is_empty() {
        return false;
    }
    let wrapped = format!("<root xmlns:m=\"{NS_M}\" xmlns:w=\"{NS_W}\">{xml}</root>");
    let Ok(doc) = roxmltree::Document::parse(&wrapped) else {
        return false;
    };
    let mut elems = doc.root_element().children().filter(roxmltree::Node::is_element);
    match (elems.next(), elems.next()) {
        (Some(e), None) => e.tag_name().namespace() == Some(NS_M) && e.tag_name().name() == expected,
        _ => false,
    }
}

// -------------------------------------------------------------------- package parts

fn document_xml(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <w:document xmlns:w=\"{NS_W}\" xmlns:m=\"{NS_M}\" xmlns:r=\"{NS_R}\" xmlns:wp=\"{NS_WP}\" \
         xmlns:a=\"{NS_A}\" xmlns:pic=\"{NS_PIC}\"><w:body>{body}</w:body></w:document>"
    )
}

fn styles_xml(font_size_pt: f64) -> String {
    // Half-points; font size is clamped to 10–13 pt by the print style.
    let sz = (font_size_pt * 2.0).round().clamp(16.0, 30.0) as u32;
    // `Válasz: ……… unit` occupies the right 85 mm of the column (tab stop leaves room for the unit).
    let short_ind = TEXT_W - 4819;
    let short_tab = TEXT_W - 600;
    let rule_border =
        "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"1\" w:color=\"000000\"/></w:pBdr>";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:styles xmlns:w=\"{NS_W}\">\
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Cambria\" w:hAnsi=\"Cambria\" w:eastAsia=\"Cambria\" w:cs=\"Cambria\"/>\
<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/><w:lang w:val=\"hu-HU\" w:eastAsia=\"hu-HU\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"100\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:jc w:val=\"both\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMBody\"><w:name w:val=\"Feladat szövege\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMTitle\"><w:name w:val=\"Feladatlap címe\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"HMSubtitle\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"40\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"32\"/><w:szCs w:val=\"32\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMSubtitle\"><w:name w:val=\"Feladatlap alcíme\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:after=\"60\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:i/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMMeta\"><w:name w:val=\"Dátum sor\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepNext/><w:spacing w:after=\"0\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:sz w:val=\"21\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMTotal\"><w:name w:val=\"Összpontszám\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepNext/><w:spacing w:after=\"0\"/><w:jc w:val=\"right\"/></w:pPr><w:rPr><w:sz w:val=\"21\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMRule\"><w:name w:val=\"Fejléc vonal\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr>{rule_border}<w:spacing w:before=\"0\" w:after=\"200\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr><w:rPr><w:sz w:val=\"8\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMHeaderCell\"><w:name w:val=\"Fejléc cella\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"0\" w:after=\"20\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMTaskHeading\"><w:name w:val=\"Feladat fejléce\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"HMBody\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:keepLines/><w:tabs><w:tab w:val=\"right\" w:pos=\"{TEXT_W}\"/></w:tabs><w:spacing w:before=\"400\" w:after=\"140\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMFigure\"><w:name w:val=\"Ábra\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepLines/><w:spacing w:before=\"60\" w:after=\"60\"/><w:jc w:val=\"center\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMAnswerLine\"><w:name w:val=\"Kidolgozási sor\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:pBdr><w:between w:val=\"dotted\" w:sz=\"4\" w:space=\"1\" w:color=\"404040\"/><w:bottom w:val=\"dotted\" w:sz=\"4\" w:space=\"1\" w:color=\"404040\"/></w:pBdr>\
<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"482\" w:lineRule=\"exact\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMAnswerImage\"><w:name w:val=\"Kidolgozási hely (ábra)\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepLines/><w:spacing w:before=\"120\" w:after=\"0\"/><w:jc w:val=\"center\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMShortAnswer\"><w:name w:val=\"Rövid válasz\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{short_tab}\"/></w:tabs><w:spacing w:before=\"200\" w:after=\"0\"/><w:ind w:left=\"{short_ind}\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMTableCell\"><w:name w:val=\"Táblázat cella\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"40\" w:after=\"40\"/><w:jc w:val=\"center\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMSource\"><w:name w:val=\"Forrás\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepNext/><w:spacing w:after=\"40\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:color w:val=\"404040\"/><w:sz w:val=\"17\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMStatement\"><w:name w:val=\"Feladat szövege (megoldásban)\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"6\" w:space=\"6\" w:color=\"404040\"/></w:pBdr><w:ind w:left=\"170\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMSolutionLabel\"><w:name w:val=\"Megoldás címke\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"100\" w:after=\"40\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"20\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMGuideHead\"><w:name w:val=\"Megoldókulcs fejléc\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"140\" w:after=\"60\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:sz w:val=\"21\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMGuideCell\"><w:name w:val=\"Megoldókulcs lépés\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"0\" w:after=\"40\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMGuidePoints\"><w:name w:val=\"Megoldókulcs pont\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:jc w:val=\"right\"/></w:pPr><w:rPr><w:sz w:val=\"21\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMGuideNote\"><w:name w:val=\"Megoldókulcs megjegyzés\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"0\" w:after=\"20\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:i/><w:color w:val=\"404040\"/><w:sz w:val=\"18\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMGuideRemark\"><w:name w:val=\"Megoldókulcs megjegyzése\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:spacing w:before=\"40\" w:after=\"80\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"HMNoSolution\"><w:name w:val=\"Hiányzó megoldás\"/><w:basedOn w:val=\"Normal\"/>\
<w:rPr><w:i/><w:color w:val=\"404040\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/>\
<w:pPr><w:jc w:val=\"center\"/><w:spacing w:after=\"0\"/></w:pPr><w:rPr><w:color w:val=\"404040\"/><w:sz w:val=\"18\"/></w:rPr></w:style>\
</w:styles>"
    )
}

fn settings_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:settings xmlns:w=\"{NS_W}\" xmlns:m=\"{NS_M}\"><w:autoHyphenation/><w:defaultTabStop w:val=\"708\"/>\
<w:characterSpacingControl w:val=\"doNotCompress\"/>\
<m:mathPr><m:mathFont m:val=\"Cambria Math\"/><m:brkBin m:val=\"before\"/><m:brkBinSub m:val=\"--\"/>\
<m:smallFrac m:val=\"0\"/><m:dispDef/><m:lMargin m:val=\"0\"/><m:rMargin m:val=\"0\"/><m:defJc m:val=\"centerGroup\"/>\
<m:wrapIndent m:val=\"1440\"/><m:intLim m:val=\"subSup\"/><m:naryLim m:val=\"undOvr\"/></m:mathPr>\
<w:themeFontLang w:val=\"hu-HU\"/>\
<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat>\
</w:settings>"
    )
}

fn footer_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:ftr xmlns:w=\"{NS_W}\"><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>\
<w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple>\
<w:r><w:t xml:space=\"preserve\">. oldal / </w:t></w:r>\
<w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>"
    )
}

fn content_types_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"png\" ContentType=\"image/png\"/>\
<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
<Default Extension=\"svg\" ContentType=\"image/svg+xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>\
<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\
</Types>"
        .to_string()
}

fn root_rels_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\
</Relationships>"
        .to_string()
}

fn document_rels_xml(images: &[(String, String)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rIdStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
<Relationship Id=\"rIdSettings\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>\
<Relationship Id=\"rIdFooter\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>",
    );
    for (id, target) in images {
        let _ = write!(
            s,
            "<Relationship Id=\"{id}\" Type=\"{REL_IMAGE}\" Target=\"{}\"/>",
            escape(target)
        );
    }
    s.push_str("</Relationships>");
    s
}

fn core_xml(title: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
<dc:title>{}</dc:title><dc:creator>Hahn-Matek</dc:creator><dc:language>hu-HU</dc:language></cp:coreProperties>",
        escape(title)
    )
}

fn app_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\
<Application>Hahn-Matek</Application></Properties>"
        .to_string()
}

fn package(
    ws: &Worksheet,
    sheet: &Sheet,
    body: &str,
    media: &[Media],
    rels: &[(String, String)],
) -> zip::result::ZipResult<Vec<u8>> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let stored = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default());
    let title = match (&sheet.group_label, sheet.solutions) {
        (Some(l), true) => format!("{} – Modellmegoldás ({l} csoport)", ws.title),
        (None, true) => format!("{} – Modellmegoldás", ws.title),
        (Some(l), false) => format!("{} – {l} csoport", ws.title),
        (None, false) => ws.title.clone(),
    };
    let parts: [(&str, String); 9] = [
        ("[Content_Types].xml", content_types_xml()),
        ("_rels/.rels", root_rels_xml()),
        ("docProps/core.xml", core_xml(&title)),
        ("docProps/app.xml", app_xml()),
        ("word/document.xml", document_xml(body)),
        ("word/styles.xml", styles_xml(sheet.style.font_size_pt)),
        ("word/settings.xml", settings_xml()),
        ("word/footer1.xml", footer_xml()),
        ("word/_rels/document.xml.rels", document_rels_xml(rels)),
    ];
    for (name, data) in parts {
        zw.start_file(name, opts)?;
        zw.write_all(data.as_bytes())?;
    }
    for m in media {
        // PNG/JPEG are already compressed.
        let o = if m.path.ends_with(".svg") { opts } else { stored };
        zw.start_file(m.path.as_str(), o)?;
        zw.write_all(&m.bytes)?;
    }
    Ok(zw.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emu_conversion() {
        assert_eq!(mm_to_emu(1.0), 36_000);
        assert_eq!(mm_to_emu(70.0), 2_520_000);
        assert_eq!(mm_to_emu(25.4), 914_400); // one inch
        assert_eq!(mm_to_emu(-3.0), 1);
        assert_eq!(mm_to_emu(f64::NAN), 1);
    }

    #[test]
    fn touching_tables_get_a_spacer() {
        let t = "<w:tbl><w:tr/></w:tbl>".to_string();
        let out = separate_tables(vec![t.clone(), t.clone(), "<w:p/>".into(), t.clone()]);
        assert_eq!(out.len(), 5);
        assert_eq!(out[1], TABLE_SPACER_PARA);
    }

    #[test]
    fn alpha_labels() {
        assert_eq!(alpha_label(1), "a");
        assert_eq!(alpha_label(2), "b");
        assert_eq!(alpha_label(26), "z");
        assert_eq!(alpha_label(27), "aa");
    }

    #[test]
    fn omml_validation() {
        assert!(omml_is_valid(
            "<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>",
            "oMath"
        ));
        assert!(!omml_is_valid(
            "<m:oMath><m:r><m:t>x<5</m:t></m:r></m:oMath>",
            "oMath"
        ));
        assert!(!omml_is_valid("<m:oMath/><m:oMath/>", "oMath"));
        assert!(!omml_is_valid("<w:p/>", "oMath"));
        assert!(omml_is_valid(
            "<m:oMathPara><m:oMath/></m:oMathPara>",
            "oMathPara"
        ));
    }

    #[test]
    fn styles_and_parts_are_well_formed() {
        for xml in [
            styles_xml(11.0),
            settings_xml(),
            footer_xml(),
            content_types_xml(),
            root_rels_xml(),
            document_rels_xml(&[("rIdImg1".into(), "media/image1.png".into())]),
            core_xml("Győző <&> ŐRZŐ"),
            app_xml(),
        ] {
            roxmltree::Document::parse(&xml).expect(&xml);
        }
        assert!(styles_xml(11.0).contains("w:val=\"hu-HU\""));
    }
}
