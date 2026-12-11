//! F. Statistical charts (ADR-022): snapshots of every chart type and mode, SVG lint, validation, hit regions,
//! physical sizing and a no-panic property test (ADR-021 §3, §10).

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn base(chart: ChartType) -> ChartSpec {
    let DiagramSpec::Chart(mut s) = default_spec("chart").unwrap() else {
        unreachable!()
    };
    s.chart = chart;
    s
}

fn series(name: &str, values: &[f64]) -> ChartSeries {
    ChartSeries {
        name: name.into(),
        values: values.to_vec(),
    }
}

fn cases() -> Vec<(&'static str, ChartSpec)> {
    let mut v = vec![("chart_default_bar", base(ChartType::Bar))];

    // Two groups, coffee consumption (corpus 1405/17).
    let mut g = base(ChartType::GroupedBar);
    g.categories = ["0", "1", "2", "3", "4 vagy több"].map(String::from).to_vec();
    g.series = vec![
        series("nők", &[4.0, 9.0, 7.0, 3.0, 1.0]),
        series("férfiak", &[6.0, 5.0, 8.0, 4.0, 2.0]),
    ];
    g.x_title = "elfogyasztott kávé (csésze/nap)".into();
    g.y_title = "fő".into();
    g.value_labels = false;
    v.push(("chart_grouped_two_series", g.clone()));
    // Chosen fills: solid black and white bars (a common textbook look); the pie keeps the palette after them.
    let mut gf = g;
    gf.fills = vec![Fill::Solid, Fill::White];
    v.push(("chart_grouped_chosen_fills", gf));

    let mut h = base(ChartType::Histogram);
    h.categories = ["[0; 10[", "[10; 20[", "[20; 30[", "[30; 40["]
        .map(String::from)
        .to_vec();
    h.series = vec![series("", &[3.0, 8.0, 11.0, 5.0])];
    h.x_title = "pontszám".into();
    h.y_title = "gyakoriság".into();
    v.push(("chart_histogram", h));

    let mut p = base(ChartType::Pie);
    p.categories = ["busz", "villamos", "gyalog", "kerékpár", "autó"]
        .map(String::from)
        .to_vec();
    p.series = vec![series("", &[12.0, 8.0, 6.0, 3.0, 1.0])];
    v.push(("chart_pie_percent", p.clone()));
    let mut pa = p.clone();
    pa.pie_show = PieLabel::Angle;
    v.push(("chart_pie_angle", pa));
    let mut pf = p.clone();
    pf.categories = vec!["egész".into()];
    pf.series = vec![series("", &[5.0])];
    v.push(("chart_pie_full_circle", pf));

    let mut l = base(ChartType::Line);
    l.categories = ["2019", "2020", "2021", "2022", "2023"]
        .map(String::from)
        .to_vec();
    l.series = vec![
        series("A bolt", &[120.0, 135.0, 128.0, 150.0, 162.0]),
        series("B bolt", &[90.0, 110.0, 140.0, 138.0, 145.0]),
    ];
    l.y_title = "eladott cukor (kg)".into();
    l.value_labels = false;
    v.push(("chart_line_two_series", l));

    let mut sc = base(ChartType::Scatter);
    sc.points = vec![
        [18.0, 54.0],
        [20.0, 60.0],
        [22.0, 63.0],
        [25.0, 71.0],
        [27.0, 74.0],
        [30.0, 82.0],
    ];
    sc.x_title = "hőmérséklet (°C)".into();
    sc.y_title = "eladott fagylalt (adag)".into();
    v.push(("chart_scatter_offset_axes", sc));

    let mut b = base(ChartType::BoxPlot);
    b.raw = vec![2.0, 3.0, 3.0, 4.0, 5.0, 5.0, 5.0, 6.0, 7.0, 9.0, 10.0];
    b.x_title = "dobott pont".into();
    b.value_labels = true;
    v.push(("chart_box_plot_raw", b.clone()));
    let mut bt = b.clone();
    bt.raw.clear();
    bt.five_number = Some([0.0, 0.0, 0.0, 0.0, 0.0]);
    bt.blank = ChartBlank::AxesOnly;
    bt.y_min = Some(0.0);
    bt.y_max = Some(20.0);
    bt.y_step = Some(2.0);
    v.push(("chart_box_plot_template", bt));

    let mut ao = base(ChartType::Bar);
    ao.blank = ChartBlank::AxesOnly;
    v.push(("chart_bar_axes_only", ao));

    // Read-off exercises: the data is drawn, the values are boxes.
    let mut vh = base(ChartType::Bar);
    vh.blank = ChartBlank::ValuesHidden;
    v.push(("chart_bar_values_hidden", vh));
    let mut ph = base(ChartType::Pie);
    ph.blank = ChartBlank::ValuesHidden;
    v.push(("chart_pie_values_hidden", ph));
    let mut lh = base(ChartType::Line);
    lh.blank = ChartBlank::ValuesHidden;
    v.push(("chart_line_values_hidden", lh));

    let mut long = base(ChartType::Bar);
    long.categories = [
        "matematika",
        "magyar irodalom",
        "történelem",
        "angol nyelv",
        "testnevelés",
        "informatika",
    ]
    .map(String::from)
    .to_vec();
    long.series = vec![series("", &[4.2, 3.9, 4.5, 4.8, 4.9, 4.1])];
    long.y_title = "átlag".into();
    long.y_min = Some(0.0);
    long.y_max = Some(5.0);
    long.y_step = Some(1.0);
    v.push(("chart_rotated_categories_decimals", long));

    let mut neg = base(ChartType::Bar);
    neg.categories = ["jan.", "febr.", "márc.", "ápr."].map(String::from).to_vec();
    neg.series = vec![series("", &[-3.5, -1.0, 4.0, 9.5])];
    neg.y_title = "°C".into();
    v.push(("chart_negative_values", neg));
    v
}

#[test]
fn chart_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let ds = DiagramSpec::Chart(spec);
        let out = render(&ds).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        support::lint_svg(name, &out.svg);
        support::freeze_if_requested(&format!("case-{name}"), &ds);
        assert!(!out.alt_hu.trim().is_empty(), "{name}");
        assert_eq!(render(&ds).unwrap(), out, "{name}: deterministic");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(name, out.svg);
    }
}

#[test]
fn alt_texts_are_hungarian() {
    let out = render(&default_spec("chart").unwrap()).unwrap();
    assert_eq!(
        out.alt_hu,
        "Oszlopdiagram (darab): hétfő 12, kedd 15, szerda 9, csütörtök 18, péntek 14"
    );
    let b = cases()
        .into_iter()
        .find(|c| c.0 == "chart_box_plot_raw")
        .unwrap()
        .1;
    // 2, 3, 3, 4, 5 | 5 | 5, 6, 7, 9, 10 → Q1 = 3, Q3 = 7 (half-median method, ADR-022).
    assert_eq!(
        render(&DiagramSpec::Chart(b)).unwrap().alt_hu,
        "Doboz-ábra: minimum 2, alsó kvartilis 3, medián 5, felső kvartilis 7, maximum 10"
    );
    let p = cases()
        .into_iter()
        .find(|c| c.0 == "chart_pie_percent")
        .unwrap()
        .1;
    assert!(
        render(&DiagramSpec::Chart(p))
            .unwrap()
            .alt_hu
            .starts_with("Kördiagram: busz 40%, villamos 26,7%")
    );
}

#[test]
fn validation_errors() {
    let bad = |f: &dyn Fn(&mut ChartSpec)| {
        let mut s = base(ChartType::Bar);
        f(&mut s);
        render(&DiagramSpec::Chart(s)).unwrap_err()
    };
    assert_eq!(
        bad(&|s| s.series[0].values.pop().map(|_| ()).unwrap()),
        DiagramError::InvalidData
    );
    assert_eq!(
        bad(&|s| s.series[0].values[0] = f64::NAN),
        DiagramError::InvalidData
    );
    assert_eq!(bad(&|s| s.categories.clear()), DiagramError::InvalidCount);
    assert_eq!(
        bad(&|s| s.series = vec![s.series[0].clone(); 4]),
        DiagramError::InvalidCount
    );
    assert_eq!(bad(&|s| s.y_step = Some(0.0)), DiagramError::InvalidRange);
    assert_eq!(
        bad(&|s| s.fills = vec![Fill::Solid; 13]),
        DiagramError::InvalidCount
    );
    assert_eq!(
        bad(&|s| (s.y_min, s.y_max) = (Some(5.0), Some(1.0))),
        DiagramError::InvalidRange
    );
    // Bars start at 0 (ADR-022 §3); a line chart may start higher.
    assert_eq!(
        bad(&|s| (s.y_min, s.y_max) = (Some(50.0), Some(100.0))),
        DiagramError::InvalidRange
    );
    let mut line = base(ChartType::Line);
    (line.y_min, line.y_max) = (Some(5.0), Some(30.0));
    assert!(render(&DiagramSpec::Chart(line)).is_ok());
    assert_eq!(
        bad(&|s| {
            s.chart = ChartType::Pie;
            s.series[0].values = vec![1.0, -1.0, 2.0, 3.0, 4.0];
        }),
        DiagramError::InvalidData
    );
    assert_eq!(
        bad(&|s| {
            s.chart = ChartType::BoxPlot;
            s.five_number = Some([1.0, 3.0, 2.0, 4.0, 5.0]);
        }),
        DiagramError::InvalidData
    );
    assert_eq!(
        bad(&|s| {
            s.chart = ChartType::Scatter;
        }),
        DiagramError::InvalidCount
    );
}

#[test]
fn minimal_json_uses_defaults() {
    let spec: DiagramSpec = serde_json::from_str(
        r#"{"kind":"chart","chart":"pie","categories":["A","B"],"series":[{"name":"","values":[1,3]}]}"#,
    )
    .unwrap();
    let out = render(&spec).unwrap();
    assert!(
        out.alt_hu.contains("A 25%") && out.alt_hu.contains("B 75%"),
        "{}",
        out.alt_hu
    );
}

#[test]
fn hit_regions_cover_bars_and_sectors() {
    let bar = default_spec("chart").unwrap();
    let ids: Vec<String> = hit_regions(&bar).into_iter().map(|r| r.id).collect();
    assert_eq!(ids, ["bar:0:0", "bar:0:1", "bar:0:2", "bar:0:3", "bar:0:4"]);
    let p = cases()
        .into_iter()
        .find(|c| c.0 == "chart_pie_percent")
        .unwrap()
        .1;
    let regions = hit_regions(&DiagramSpec::Chart(p));
    assert_eq!(regions.len(), 5);
    assert!(regions.iter().all(|r| r.kind == HitKind::Sector));
}

#[test]
fn physical_sizing_keeps_label_size_constant() {
    // ADR-021 §5: a narrower print width gives a narrower viewBox, but the same font size in px (= same print size).
    let spec = default_spec("chart").unwrap();
    let wide = render_with(
        &spec,
        &RenderOpts {
            print_width_mm: Some(140.0),
        },
    )
    .unwrap();
    let narrow = render_with(
        &spec,
        &RenderOpts {
            print_width_mm: Some(70.0),
        },
    )
    .unwrap();
    assert!(
        wide.width > narrow.width * 1.6,
        "{} vs {}",
        wide.width,
        narrow.width
    );
    for out in [&wide, &narrow] {
        assert!(out.svg.contains(r#"font-size="13.3""#));
    }
    assert_eq!(
        render(&spec).unwrap(),
        render_with(&spec, &RenderOpts::default()).unwrap()
    );
}

fn arb_chart() -> impl Strategy<Value = ChartSpec> {
    let types = prop_oneof![
        Just(ChartType::Bar),
        Just(ChartType::GroupedBar),
        Just(ChartType::Histogram),
        Just(ChartType::Pie),
        Just(ChartType::Line),
        Just(ChartType::Scatter),
        Just(ChartType::BoxPlot),
    ];
    let num = prop_oneof![
        -1e6..1e6f64,
        Just(0.0),
        Just(f64::NAN),
        Just(f64::INFINITY),
        -5.0..5.0f64
    ];
    (
        types,
        0usize..35,
        0usize..5,
        prop::collection::vec(num.clone(), 0..40),
        prop::collection::vec(num.clone(), 0..12),
        proptest::option::of(num.clone()),
        proptest::option::of(num.clone()),
        proptest::option::of(num),
        any::<bool>(),
    )
        .prop_map(|(chart, ncat, nser, vals, raw, y_min, y_max, y_step, flag)| {
            let mut s = base(chart);
            s.categories = (0..ncat).map(|i| format!("k{i}")).collect();
            s.series = (0..nser)
                .map(|k| ChartSeries {
                    name: format!("s{k}"),
                    values: (0..ncat)
                        .map(|i| vals.get(i + k).copied().unwrap_or(1.0))
                        .collect(),
                })
                .collect();
            s.points = vals
                .chunks(2)
                .filter(|c| c.len() == 2)
                .map(|c| [c[0], c[1]])
                .collect();
            s.raw = raw;
            (s.y_min, s.y_max, s.y_step) = (y_min, y_max, y_step);
            s.value_labels = flag;
            if flag {
                s.blank = ChartBlank::AxesOnly;
            }
            s
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]
    #[test]
    fn any_chart_renders_or_errors_quickly(spec in arb_chart()) {
        let t = std::time::Instant::now();
        let ds = DiagramSpec::Chart(spec);
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        let _ = hit_regions(&ds);
        prop_assert!(t.elapsed().as_millis() < 500, "too slow: {:?}", t.elapsed());
    }
}

#[test]
fn a_spec_without_fills_reads_and_writes_without_them() {
    let s: DiagramSpec = serde_json::from_str(
        r#"{"kind":"chart","chart":"bar","categories":["a","b"],"series":[{"name":"","values":[1,2]}]}"#,
    )
    .unwrap();
    let DiagramSpec::Chart(c) = &s else { unreachable!() };
    assert!(c.fills.is_empty());
    assert!(!serde_json::to_string(&s).unwrap().contains("fills"));
    render(&s).unwrap();
}
