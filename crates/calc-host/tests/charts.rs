//! dc-6yw: charts as calc-host gives them to a skin, against what Excel 16.0.20430 draws for the
//! same workbook (tests/fixtures/dc_6yw: charts.xlsx, authored in Excel by make-charts.ps1, which
//! recorded each chart's type, title, corner cells and series (`Chart.SeriesCollection(i).Values`
//! and `.XValues`) in charts-excel.txt, before and after B2 is set to 40, and printed the sheet to
//! charts-excel.pdf).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_host::chart::text_of;
use calc_host::value::{CellKey, SheetId};
use calc_host::{
    ChartKind, ChartPlace, ChartView, HostOptions, HostSession, MemorySource, OpenPolicy,
    PackageRead, SkinIntent,
};
use std::sync::Arc;

const WORKBOOK: &[u8] = include_bytes!("fixtures/dc_6yw/charts.xlsx");
const EXCEL: &str = include_str!("fixtures/dc_6yw/charts-excel.txt");

fn session() -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(WORKBOOK.to_vec()));
    let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default())
        .expect("it opens");
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    session
}

fn at(sheet: SheetId, address: &str) -> CellKey {
    let split = address.find(|c: char| c.is_ascii_digit()).unwrap();
    let (letters, digits) = address.split_at(split);
    let column = letters
        .bytes()
        .fold(0u32, |n, b| n * 26 + u32::from(b - b'A' + 1));
    CellKey::new(sheet, digits.parse().unwrap(), column).unwrap()
}

/// Excel's `XlChartType` for a plot as calc-host gives it.
fn chart_type(chart: &ChartView) -> i32 {
    let plot = &chart.plots[0];
    match (&plot.kind, plot.stacked, plot.percent) {
        (ChartKind::Column, false, _) => 51,
        (ChartKind::Column, true, false) => 52,
        (ChartKind::Bar, false, _) => 57,
        (ChartKind::Bar, true, false) => 58,
        (ChartKind::Line, false, _) => 4,
        (ChartKind::Area, false, _) => 1,
        (ChartKind::Area, true, false) => 76,
        (ChartKind::Pie, ..) => 5,
        (ChartKind::Doughnut, ..) => -4120,
        (ChartKind::Scatter, ..) => -4169,
        _ => 0,
    }
}

fn joined(values: impl Iterator<Item = String>) -> String {
    values.collect::<Vec<_>>().join(";")
}

fn numbers(values: &[Option<f64>]) -> String {
    joined(
        values
            .iter()
            .map(|v| v.map(|n| format!("{n}")).unwrap_or_default()),
    )
}

fn labels(chart: &ChartView, series: usize) -> String {
    joined(
        chart.plots[0].series[series]
            .categories
            .iter()
            .map(|v| v.as_ref().map(text_of).unwrap_or_default()),
    )
}

/// Every chart's type, title and corners, and every series' name, values and X values, as Excel
/// gives them; then the values after an edit and the recalculation it brings.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6yw__charts_show_what_excel_draws() {
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let (charts, unread) = session.host().charts(sheet);
    assert_eq!(unread, 0);
    let mut compared = 0;
    for line in EXCEL.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["chart", n, kind, title, top_left, bottom_right] => {
                let chart = &charts[n.parse::<usize>().unwrap() - 1];
                assert_eq!(chart_type(chart).to_string(), kind, "chart {n}");
                assert_eq!(chart.title.as_deref(), Some(title), "chart {n}");
                let ChartPlace::Cells { from, to } = chart.place else {
                    panic!("chart {n} is anchored at two cells");
                };
                assert_eq!(from.cell, at(sheet, top_left), "chart {n}");
                assert_eq!(to.cell, at(sheet, bottom_right), "chart {n}");
            }
            ["series", n, i, name, values, x_values] => {
                let chart = &charts[n.parse::<usize>().unwrap() - 1];
                let i = i.parse::<usize>().unwrap() - 1;
                let series = &chart.plots[0].series[i];
                assert_eq!(series.name, name, "chart {n} series {i}");
                assert_eq!(numbers(&series.values), values, "chart {n} series {i}");
                assert_eq!(labels(chart, i), x_values, "chart {n} series {i}");
                assert!(!series.cached);
            }
            ["after", ..] => continue,
            _ => panic!("an unexpected line: {line}"),
        }
        compared += 1;
    }
    assert_eq!(compared, 15);

    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: at(sheet, "B2"),
                text: "40".to_owned(),
            })
            .accepted()
    );
    let (charts, _) = session.host().charts(sheet);
    let mut after = 0;
    for line in EXCEL.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if let ["after", n, i, values, x_values] = fields[..] {
            let chart = &charts[n.parse::<usize>().unwrap() - 1];
            let i = i.parse::<usize>().unwrap() - 1;
            assert_eq!(
                numbers(&chart.plots[0].series[i].values),
                values,
                "chart {n}"
            );
            assert_eq!(labels(chart, i), x_values, "chart {n}");
            after += 1;
        }
    }
    assert_eq!(after, 9);
}

/// The plots' grouping and colours: the theme's accents by series, by point for a pie.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6yw__chart_colours_follow_the_theme() {
    let session = session();
    let sheet = session.host().sheets()[0].id();
    let (charts, _) = session.host().charts(sheet);
    assert_eq!(charts.len(), 6);
    let column = &charts[0].plots[0];
    assert_eq!(column.series[0].color, charts[0].palette[0]);
    assert_eq!(column.series[1].color, charts[0].palette[1]);
    assert!(charts[4].plots[0].vary_colors);
    assert_eq!(charts[0].legend.as_deref(), Some("r"));
    assert_eq!(
        charts[0].palette[0], "156082",
        "the Office 2023 theme's accent1"
    );
}

/// Authored title/legend edits retain plot records and use ordinary history and Save.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e5z5__properties_save_undo_and_preserve_other_parts() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let source = book.host().loaded().snapshot(book.host().model());
    let history = book.history_depth();
    let title = "Quarterly & Ω <2026>";
    let command = calc_host::WorkbookCommand::ChartProperties {
        sheet,
        revision: book.host().revision().get(),
        part: before[0].part.clone(),
        title: Some(title.into()),
        set_title: true,
        legend: Some(false),
    };
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let batch = calc_doc_model::OpBatch {
        base: book.host().revision(),
        operations: vec![calc_doc_model::WorkbookOp::SetCharts {
            sheet,
            charts: book.host().model().definitions().charts(sheet).to_vec(),
        }],
    };
    assert!(
        matches!(
            calc_doc_model::encode_batch(&batch, book.host().model()),
            Err(calc_doc_model::EncodeError::Charts { operation: 0 })
        ),
        "wire version 1 must explicitly refuse chart authoring"
    );
    let after = book.host().charts(sheet).0;
    assert_eq!(after[0].title.as_deref(), Some(title));
    assert_eq!(after[0].legend, None);
    assert_eq!(after[0].plots, before[0].plots);
    assert_eq!(after[1..], before[1..]);
    assert_eq!(book.history_depth(), (history.0 + 1, 0));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    let mut bytes = Vec::new();
    book.save(&calc_host::SavePolicy::default(), &mut bytes)
        .unwrap();
    let mut reopened = HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    assert!(reopened.dispatch(SkinIntent::Recalculate).accepted());
    assert_eq!(reopened.host().charts(sheet).0, after);
    let saved = reopened.host().loaded().snapshot(reopened.host().model());
    let read = |package: &calc_doc::Package, part: &str| {
        String::from_utf8(package.read_xml(part).unwrap().bytes().to_vec()).unwrap()
    };
    let original = read(source.package(), &before[0].part);
    let edited = read(saved.package(), &before[0].part);
    let plot = |xml: &str| {
        let start = xml.find("<c:plotArea").unwrap();
        let end = xml.find("</c:plotArea>").unwrap() + "</c:plotArea>".len();
        xml[start..end].to_owned()
    };
    assert_eq!(plot(&original), plot(&edited));
    let title_xml = &edited[edited.find("<c:title").unwrap()..edited.find("</c:title>").unwrap()];
    assert!(title_xml.contains("<a:rPr lang=\"en-ZA\"/>"));
    assert!(title_xml.contains("<a:pPr><a:defRPr/></a:pPr>"));
    assert!(title_xml.contains("<c:overlay val=\"0\"/>"));
    for chart in &before[1..] {
        assert_eq!(
            read(source.package(), &chart.part),
            read(saved.package(), &chart.part)
        );
    }
    assert!(
        reopened
            .dispatch(SkinIntent::EnterCell {
                at: at(sheet, "B2"),
                text: "40".into()
            })
            .accepted()
    );
    assert_eq!(
        reopened.host().charts(sheet).0[0].plots[0].series[0].values[0],
        Some(40.)
    );
    assert!(
        reopened
            .dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(
                    sheet,
                    calc_host::Axis::Rows,
                    calc_host::AxisChange::Insert,
                    2,
                    1
                )
                .unwrap()
            ))
            .accepted()
    );
    let shifted = reopened.host().charts(sheet).0;
    assert_eq!(shifted[0].title.as_deref(), Some(title));
    assert_eq!(shifted[0].plots[0].series[0].values[0], Some(40.));
    let mut bytes = Vec::new();
    reopened
        .save(&calc_host::SavePolicy::default(), &mut bytes)
        .unwrap();
    let mut final_book = HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    assert!(final_book.dispatch(SkinIntent::Recalculate).accepted());
    assert_eq!(
        final_book.host().charts(sheet).0,
        shifted,
        "chart metadata composes with the structural writer"
    );
}

/// Clearing a one-series title disables the automatic fallback; adding it after reopen persists.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e5z5__deleted_title_and_legend_can_be_added_after_reopen() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let part = book.host().charts(sheet).0[4].part.clone();
    for (title, legend) in [
        (None, false),
        (Some("Restored title"), true),
        (Some("Revised title"), true),
    ] {
        let command = calc_host::WorkbookCommand::ChartProperties {
            sheet,
            revision: book.host().revision().get(),
            part: part.clone(),
            title: title.map(str::to_owned),
            set_title: true,
            legend: Some(legend),
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        book = HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let chart = &book.host().charts(sheet).0[4];
        assert_eq!(chart.title.as_deref(), title);
        assert_eq!(chart.legend.is_some(), legend);
    }
}

/// Invalid or stale edits refuse before revision, history or the authored chart changes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e5z5__stale_and_invalid_properties_do_not_mutate() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    for (expected, part, title) in [
        (revision.get() + 1, before[0].part.clone(), "Stale".into()),
        (
            revision.get(),
            "xl/charts/missing.xml".into(),
            "Missing".into(),
        ),
        (
            revision.get(),
            before[0].part.clone(),
            "Invalid\u{1}title".into(),
        ),
    ] {
        assert!(
            !book
                .dispatch(SkinIntent::Command(
                    calc_host::WorkbookCommand::ChartProperties {
                        sheet,
                        revision: expected,
                        part,
                        title: Some(title),
                        set_title: true,
                        legend: Some(false)
                    }
                ))
                .accepted()
        );
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, before);
    }
}

fn series_command(
    book: &HostSession,
    plot: u32,
    series: Option<u32>,
    name: Option<&str>,
    categories: Option<&str>,
    values: Option<&str>,
    remove: bool,
) -> calc_host::WorkbookCommand {
    let sheet = book.host().sheets()[0].id();
    calc_host::WorkbookCommand::ChartSeries {
        sheet,
        revision: book.host().revision().get(),
        part: book.host().charts(sheet).0[0].part.clone(),
        plot,
        series,
        name: name.map(str::to_owned),
        categories: categories.map(Into::into),
        values: values.map(Into::into),
        remove,
    }
}
fn reopened(book: &mut HostSession) -> HostSession {
    let mut bytes = Vec::new();
    book.save(&calc_host::SavePolicy::default(), &mut bytes)
        .unwrap();
    let mut next = HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    assert!(next.dispatch(SkinIntent::Recalculate).accepted());
    next
}

/// User edits use live references, one history entry, and the same retained writer as Save.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__series_sources_history_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let history = book.history_depth();
    let command = series_command(
        &book,
        0,
        Some(0),
        Some("New & Ω <series>"),
        Some("Data!A2:A7"),
        Some("Data!C2:C7"),
        false,
    );
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let after = book.host().charts(sheet).0;
    assert_eq!(after[0].plots[0].series[0].name, "New & Ω <series>");
    assert_eq!(
        after[0].plots[0].series[0].values,
        before[0].plots[0].series[1].values
    );
    assert!(!after[0].plots[0].series[0].cached);
    assert_eq!(after[0].plots[0].series[1], before[0].plots[0].series[1]);
    assert_eq!(after[1..], before[1..]);
    assert_eq!(book.history_depth(), (history.0 + 1, 0));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    let mut next = reopened(&mut book);
    assert_eq!(next.host().charts(sheet).0, after);
    assert!(
        next.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "C2"),
            text: "99".into()
        })
        .accepted()
    );
    assert_eq!(
        next.host().charts(sheet).0[0].plots[0].series[0].values[0],
        Some(99.)
    );
    assert!(
        next.dispatch(SkinIntent::EditAxis(
            calc_host::AxisEdit::new(
                sheet,
                calc_host::Axis::Rows,
                calc_host::AxisChange::Insert,
                2,
                1
            )
            .unwrap()
        ))
        .accepted()
    );
    let shifted = next.host().charts(sheet).0;
    assert_eq!(
        reopened(&mut next).host().charts(sheet).0,
        shifted,
        "new sources compose with structural rewrites"
    );
    let original = book.host().loaded().snapshot(book.host().loaded().model());
    let saved = next.host().loaded().snapshot(next.host().model());
    for chart in &before[1..] {
        assert_eq!(
            original.package().read_xml(&chart.part).unwrap().bytes(),
            saved.package().read_xml(&chart.part).unwrap().bytes()
        );
    }
}

/// Add/remove maintain stable series identities and valid order through repeated saves.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__add_remove_series_with_linked_name() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let command = series_command(
        &book,
        0,
        None,
        Some("=Data!B1"),
        Some("Data!A2:A7"),
        Some("Data!B2:B7"),
        false,
    );
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().charts(sheet).0[0].plots[0].series.len(), 3);
    let added = book.host().charts(sheet).0[0].plots[0].series[2].clone();
    assert_eq!(
        added.name,
        book.host().charts(sheet).0[0].plots[0].series[0].name
    );
    assert_eq!(
        added.values,
        book.host().charts(sheet).0[0].plots[0].series[0].values
    );
    let command = series_command(&book, 0, Some(0), None, None, None, true);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let before = book.host().charts(sheet).0;
    let mut next = reopened(&mut book);
    assert_eq!(next.host().charts(sheet).0, before);
    let snapshot = next.host().loaded().snapshot(next.host().model());
    let bytes = snapshot.package().read_xml(&before[0].part).unwrap();
    let xml = String::from_utf8(bytes.bytes().to_vec()).unwrap();
    assert_eq!(xml.matches("<c:order").count(), 2);
    let mut reader = bytes.reader();
    let mut ids = Vec::new();
    let mut index = None;
    while let Some(event) = reader.next_event().unwrap() {
        if let calc_doc::XmlEvent::Start(e) = event {
            if e.name.local == "idx" {
                index = e.attribute("val").and_then(|v| v.parse::<u32>().ok());
            }
            if e.name.local == "order" {
                ids.push((
                    index.unwrap(),
                    e.attribute("val").unwrap().parse::<u32>().unwrap(),
                ));
            }
        }
    }
    assert_eq!(
        ids,
        vec![(1, 0), (2, 1)],
        "indices remain stable; ordering is contiguous after removal"
    );
    assert!(
        next.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "B1"),
            text: "Linked series".into()
        })
        .accepted()
    );
    assert_eq!(
        next.host().charts(sheet).0[0].plots[0].series[1].name,
        "Linked series"
    );
    let command = series_command(&next, 0, Some(1), None, None, None, true);
    assert!(next.dispatch(SkinIntent::Command(command)).accepted());
    let last = next.host().model().definitions().charts(sheet)[0].plots[0].series[0].index;
    let revision = next.host().revision();
    let history = next.history_depth();
    let command = series_command(&next, 0, Some(last), None, None, None, true);
    assert!(!next.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(next.host().revision(), revision);
    assert_eq!(next.history_depth(), history);
    let mut next = reopened(&mut next);
    assert_eq!(next.host().charts(sheet).0[0].plots[0].series.len(), 1);
    assert_eq!(
        reopened(&mut next).host().charts(sheet).0[0].plots[0]
            .series
            .len(),
        1
    );
}

/// Invalid, external, oversized, stale and two-dimensional sources refuse atomically.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__invalid_series_sources_do_not_mutate() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    for source in [
        "",
        "Missing!A1:A3",
        "[other.xlsx]Data!A1:A3",
        "Data!A1:B3",
        "Data!A1:A32768",
        "SUM(Data!A1:A3)",
    ] {
        let command = series_command(
            &book,
            0,
            Some(0),
            Some("Should not commit"),
            None,
            Some(source),
            false,
        );
        assert!(
            !book.dispatch(SkinIntent::Command(command)).accepted(),
            "{source}"
        );
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, before);
    }
    let mut command = series_command(&book, 0, Some(0), Some("Stale"), None, None, false);
    if let calc_host::WorkbookCommand::ChartSeries { revision, .. } = &mut command {
        *revision += 1;
    }
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    let command = series_command(&book, 0, Some(0), Some("=Missing!B1:B2"), None, None, false);
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
}

/// A newly authored source is transformed once when structural edits happen before its first Save.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__new_series_and_ranges_compose_with_unsaved_axis_edits() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    for series in [Some(0), None] {
        let command = series_command(
            &book,
            0,
            series,
            Some("Unsaved source"),
            Some("Data!A2:A7"),
            Some("Data!C2:C7"),
            false,
        );
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    }
    for (change, position) in [
        (calc_host::AxisChange::Insert, 2),
        (calc_host::AxisChange::Delete, 4),
    ] {
        assert!(
            book.dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(sheet, calc_host::Axis::Rows, change, position, 1)
                    .unwrap()
            ))
            .accepted()
        );
    }
    let shifted = book.host().charts(sheet).0;
    assert_eq!(reopened(&mut book).host().charts(sheet).0, shifted);
    // Another range then counts the rows as they are now, and the other series stays.
    let command = series_command(&book, 0, Some(0), Some("After structural edits"), None, Some("Data!B2:B7"), false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let changed = book.host().charts(sheet).0;
    let values = |charts: &[calc_host::ChartView], place: usize| charts[0].plots[0].series[place].values.clone();
    assert_ne!(values(&changed, 0), values(&shifted, 0));
    assert_eq!(values(&changed, 1), values(&shifted, 1));
    assert_eq!(reopened(&mut book).host().charts(sheet).0, changed);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, shifted);
}

fn axis_command(
    book: &HostSession,
    chart: usize,
    id: u32,
    min: Option<&str>,
    max: Option<&str>,
    unit: Option<&str>,
    reversed: bool,
) -> calc_host::WorkbookCommand {
    let sheet = book.host().sheets()[0].id();
    calc_host::WorkbookCommand::ChartAxis {
        sheet,
        revision: book.host().revision().get(),
        part: book.host().charts(sheet).0[chart].part.clone(),
        axis: id,
        minimum: min.map(str::to_owned),
        maximum: max.map(str::to_owned),
        major_unit: unit.map(str::to_owned),
        reversed,
    }
}
/// Bounds, unit and direction are one authored edit; other axes and chart records stay intact.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__axis_settings_history_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let history = book.history_depth();
    let id = before[0]
        .axes
        .iter()
        .find(|a| a.kind == "valAx")
        .unwrap()
        .id;
    let command = axis_command(&book, 0, id, Some("0"), Some("20"), Some("5"), true);
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let after = book.host().charts(sheet).0;
    let axis = after[0].axes.iter().find(|a| a.id == id).unwrap();
    assert_eq!(axis.minimum.as_deref(), Some("0"));
    assert_eq!(axis.maximum.as_deref(), Some("20"));
    assert_eq!(axis.major_unit.as_deref(), Some("5"));
    assert!(axis.reversed);
    assert_eq!(after[0].plots, before[0].plots);
    assert_eq!(after[1..], before[1..]);
    assert_eq!(book.history_depth(), (history.0 + 1, 0));
    let scale = calc_host::chart::chart_scale(0., 27., Some(axis)).unwrap();
    assert_eq!(
        (scale.minimum, scale.maximum, scale.step, scale.reversed),
        (0., 20., 5., true)
    );
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    let mut next = reopened(&mut book);
    assert_eq!(next.host().charts(sheet).0, after);
    let command = axis_command(&next, 0, id, None, None, None, false);
    assert!(next.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(
        reopened(&mut next).host().charts(sheet).0,
        before,
        "Automatic restores absent bounds and units after a saved reopen"
    );
}
/// dc-oxh8w.12: an axis title and tick-label format are one command, undoable, and survive a saved reopen.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_oxh8w_12__axis_title_and_number_format_save_and_reopen() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let id = before[0]
        .axes
        .iter()
        .find(|a| a.kind == "valAx")
        .unwrap()
        .id;
    let labels = |book: &HostSession, title: Option<&str>, format: Option<&str>| {
        calc_host::WorkbookCommand::ChartAxisLabels {
            sheet,
            revision: book.host().revision().get(),
            part: book.host().charts(sheet).0[0].part.clone(),
            axis: id,
            set_title: true,
            title: title.map(str::to_owned),
            set_number_format: true,
            number_format: format.map(str::to_owned),
        }
    };
    let command = labels(&book, Some("Units & more"), Some("0.00%"));
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let axis = book.host().charts(sheet).0[0]
        .axes
        .iter()
        .find(|a| a.id == id)
        .unwrap()
        .clone();
    assert_eq!(axis.title.as_deref(), Some("Units & more"));
    assert_eq!(axis.number_format.as_deref(), Some("0.00%"));
    let mut next = reopened(&mut book);
    let again = next.host().charts(sheet).0[0]
        .axes
        .iter()
        .find(|a| a.id == id)
        .unwrap()
        .clone();
    assert_eq!(again.title.as_deref(), Some("Units & more"));
    assert_eq!(again.number_format.as_deref(), Some("0.00%"));
    let command = labels(&next, None, None);
    assert!(next.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(
        reopened(&mut next).host().charts(sheet).0[0].axes,
        before[0].axes
    );
}
/// Scatter X and Y axes remain independent, and both settings compose with later source shifts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__scatter_axes_and_unsaved_structural_edits_compose() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let view = book.host().charts(sheet).0[5].clone();
    let x = view
        .axes
        .iter()
        .find(|a| a.position.as_deref() == Some("b"))
        .unwrap()
        .id;
    let y = view
        .axes
        .iter()
        .find(|a| a.position.as_deref() == Some("l"))
        .unwrap()
        .id;
    for (id, max, unit) in [(x, "50", "10"), (y, "20", "5")] {
        let command = axis_command(&book, 5, id, Some("0"), Some(max), Some(unit), false);
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{outcome:?}");
    }
    assert!(
        book.dispatch(SkinIntent::EditAxis(
            calc_host::AxisEdit::new(
                sheet,
                calc_host::Axis::Rows,
                calc_host::AxisChange::Insert,
                2,
                1
            )
            .unwrap()
        ))
        .accepted()
    );
    let after = book.host().charts(sheet).0;
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
    let axes = &after[5].axes;
    assert_eq!(
        axes.iter().find(|a| a.id == x).unwrap().maximum.as_deref(),
        Some("50")
    );
    assert_eq!(
        axes.iter().find(|a| a.id == y).unwrap().maximum.as_deref(),
        Some("20")
    );
}
/// Invalid scales and stale identities cannot change revision, history or persisted chart data.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__invalid_axis_settings_refuse_atomically() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let history = book.history_depth();
    let revision = book.host().revision();
    let id = before[0]
        .axes
        .iter()
        .find(|a| a.kind == "valAx")
        .unwrap()
        .id;
    for (min, max, unit) in [
        ("20", "10", "5"),
        ("0", "20", "0"),
        ("0", "20", "-1"),
        ("NaN", "20", "5"),
        ("0", "inf", "5"),
        ("0", "20", "0.000001"),
    ] {
        let command = axis_command(&book, 0, id, Some(min), Some(max), Some(unit), true);
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, before);
    }
    let mut command = axis_command(&book, 0, id, Some("0"), Some("20"), Some("5"), false);
    if let calc_host::WorkbookCommand::ChartAxis { revision, .. } = &mut command {
        *revision += 1;
    }
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    let command = axis_command(&book, 0, u32::MAX, None, None, None, false);
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
}

/// Axis validation uses exactly the paired points and numbered-X fallback used for drawing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__scatter_fallback_extents_validate_the_actual_display() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let chart = book.host().charts(sheet).0[5].clone();
    let command = calc_host::WorkbookCommand::ChartSeries {
        sheet,
        revision: book.host().revision().get(),
        part: chart.part.clone(),
        plot: 0,
        series: Some(0),
        name: None,
        categories: Some("".into()),
        values: None,
        remove: false,
    };
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let plot = &book.host().charts(sheet).0[5].plots[0];
    assert_eq!(calc_host::chart::scatter_ranges(plot).0, (0., 6.));
    let x = chart
        .axes
        .iter()
        .find(|a| a.position.as_deref() == Some("b"))
        .unwrap()
        .id;
    let revision = book.host().revision();
    let history = book.history_depth();
    let command = axis_command(&book, 5, x, Some("10"), None, Some("0.005"), false);
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
    let command = axis_command(&book, 5, x, Some("0.5"), Some("10.5"), Some("2.5"), false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let view = book.host().charts(sheet).0;
    assert_eq!(reopened(&mut book).host().charts(sheet).0, view);
}

fn type_command(
    book: &HostSession,
    chart: usize,
    kind: &str,
    stacked: bool,
) -> calc_host::WorkbookCommand {
    let sheet = book.host().sheets()[0].id();
    calc_host::WorkbookCommand::ChartType {
        sheet,
        revision: book.host().revision().get(),
        part: book.host().charts(sheet).0[chart].part.clone(),
        plot: 0,
        kind: kind.into(),
        stacked,
    }
}
/// Category conversions preserve sources, use one history step and save the requested type and axes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__category_types_history_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    for (kind, stacked, expected) in [
        ("line", false, ChartKind::Line),
        ("area", true, ChartKind::Area),
        ("bar", true, ChartKind::Bar),
        ("column", false, ChartKind::Column),
    ] {
        let before = book.host().charts(sheet).0;
        let history = book.history_depth();
        let command = type_command(&book, 0, kind, stacked);
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{outcome:?}");
        let after = book.host().charts(sheet).0;
        assert_eq!(after[0].plots[0].kind, expected);
        assert_eq!(after[0].plots[0].stacked, stacked);
        assert_eq!(after[0].plots[0].series, before[0].plots[0].series);
        assert_eq!(after[1..], before[1..]);
        assert_eq!(
            after[0]
                .axes
                .iter()
                .find(|a| a.kind == "valAx")
                .unwrap()
                .position
                .as_deref(),
            Some(if kind == "bar" { "b" } else { "l" })
        );
        assert_eq!(book.history_depth(), (history.0 + 1, 0));
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(book.host().charts(sheet).0, before);
        assert!(book.dispatch(SkinIntent::Redo).accepted());
        assert_eq!(book.host().charts(sheet).0, after);
        book = reopened(&mut book);
        assert_eq!(book.host().charts(sheet).0, after);
    }
}
/// Pie/doughnut conversion writes valid type-specific records without disturbing data or other charts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__pie_doughnut_defaults_and_line_specific_options() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let original = book.host().charts(sheet).0;
    for (kind, expected) in [("doughnut", ChartKind::Doughnut), ("pie", ChartKind::Pie)] {
        let command = type_command(&book, 4, kind, false);
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let after = book.host().charts(sheet).0;
        assert_eq!(after[4].plots[0].kind, expected);
        assert_eq!(after[4].plots[0].series, original[4].plots[0].series);
        book = reopened(&mut book);
        assert_eq!(book.host().charts(sheet).0, after);
        let snapshot = book.host().loaded().snapshot(book.host().model());
        let xml = snapshot.package().read_xml(&after[4].part).unwrap();
        let xml = String::from_utf8(xml.bytes().to_vec()).unwrap();
        assert_eq!(xml.contains("holeSize"), kind == "doughnut");
        assert!(xml.contains(if kind == "doughnut" {
            "<c:doughnutChart"
        } else {
            "<c:pieChart"
        }));
    }
    let command = type_command(&book, 2, "bar", false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    book = reopened(&mut book);
    let snapshot = book.host().loaded().snapshot(book.host().model());
    let xml = snapshot.package().read_xml(&original[2].part).unwrap();
    let xml = String::from_utf8(xml.bytes().to_vec()).unwrap();
    assert!(xml.contains("<c:barChart"));
    assert!(!xml.contains("<c:smooth"));
    assert!(!xml.contains("<c:marker"));
}
/// A type change composes with new sources, added series and the existing structural save pass.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__types_sources_and_unsaved_row_insertion_compose() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    for series in [Some(0), None] {
        let command = series_command(
            &book,
            0,
            series,
            Some("Typed & linked data"),
            Some("Data!A2:A7"),
            Some("Data!C2:C7"),
            false,
        );
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    }
    let command = type_command(&book, 0, "line", false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    assert!(
        book.dispatch(SkinIntent::EditAxis(
            calc_host::AxisEdit::new(
                sheet,
                calc_host::Axis::Rows,
                calc_host::AxisChange::Insert,
                2,
                1
            )
            .unwrap()
        ))
        .accepted()
    );
    let after = book.host().charts(sheet).0;
    assert_eq!(after[0].plots[0].series.len(), 3);
    assert_eq!(after[0].plots[0].series[0].values[0], Some(8.));
    assert_eq!(after[0].plots[0].kind, ChartKind::Line);
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
}
/// Unsupported families and stale targets refuse before any source or history mutation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_46__unsupported_type_changes_refuse_atomically() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    for (chart, kind, stacked) in [
        (0, "scatter", false),
        (0, "pie", false),
        (5, "line", false),
        (4, "column", false),
        (4, "pie", true),
        (0, "radar", false),
    ] {
        let command = type_command(&book, chart, kind, stacked);
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().charts(sheet).0, before);
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
    }
    let mut command = type_command(&book, 0, "line", false);
    if let calc_host::WorkbookCommand::ChartType { revision, .. } = &mut command {
        *revision += 1;
    }
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    let command = calc_host::WorkbookCommand::ChartSeries {
        sheet,
        revision: revision.get(),
        part: before[4].part.clone(),
        plot: 0,
        series: None,
        name: Some("Not added".into()),
        categories: Some("Data!A2:A7".into()),
        values: Some("Data!B2:B7".into()),
        remove: false,
    };
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
}

fn create_command(
    book: &HostSession,
    range: &str,
    kind: &str,
    rows: bool,
    headers: bool,
    categories: bool,
) -> calc_host::WorkbookCommand {
    let sheet = book.host().sheets()[0].id();
    let (first, last) = range.split_once(':').unwrap_or((range, range));
    calc_host::WorkbookCommand::ChartCreate {
        revision: book.host().revision().get(),
        area: calc_value::GridArea::new(at(sheet, first), at(sheet, last)).unwrap(),
        kind: kind.into(),
        rows,
        headers,
        categories,
    }
}

/// Creating a chart appends to an existing drawing, follows live edits, and participates in history.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_49__selection_creation_keeps_imported_frames_and_history() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let original = book.host().charts(sheet).0;
    let original_package = book.host().loaded().snapshot(book.host().model());
    let history = book.history_depth();
    let command = create_command(&book, "A1:C7", "column", false, true, true);
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    assert_eq!(book.history_depth(), (history.0 + 1, 0));
    let charts = book.host().charts(sheet).0;
    assert_eq!(charts.len(), 7);
    assert_eq!(&charts[..6], original);
    let added = &charts[6];
    assert_eq!(added.plots[0].series[0].name, "North");
    assert_eq!(labels(added, 0), "Jan;Feb;Mar;Apr;May;Jun");
    assert_eq!(
        numbers(&added.plots[0].series[1].values),
        "8;11;14;10;19;13"
    );
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, original);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "B2"),
            text: "43".into()
        })
        .accepted()
    );
    assert_eq!(
        book.host().charts(sheet).0[6].plots[0].series[0].values[0],
        Some(43.)
    );
    let reopened = reopened(&mut book);
    let charts = reopened.host().charts(sheet).0;
    assert_eq!(charts.len(), 7);
    assert_eq!(charts[6].plots[0].series[0].values[0], Some(43.));
    assert!(!charts[6].plots[0].series[0].cached);
    let saved = reopened.host().loaded().snapshot(reopened.host().model());
    // Only the saved points of the changed cell and of its total differ, as in Excel.
    let text = |package: &calc_doc::DocumentSnapshot, part: &str| {
        String::from_utf8(package.package().read_xml(part).unwrap().bytes().to_vec()).unwrap()
    };
    let point = |value: &str| format!(r#"<c:pt idx="0"><c:v>{value}</c:v></c:pt>"#);
    for chart in &original {
        assert_eq!(
            text(&original_package, &chart.part).replace(&point("12"), &point("43")).replace(&point("20"), &point("51")),
            text(&saved, &chart.part),
            "imported chart part {}",
            chart.part
        );
    }
}

/// The first drawing and subsequent frames save through the application's ordinary blank package.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_49__first_chart_multiple_types_and_row_orientation_save() {
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = book.host().sheets()[0].id();
    for (address, text) in [
        ("A1", "Month"),
        ("B1", "North"),
        ("C1", "South"),
        ("A2", "Jan"),
        ("B2", "2"),
        ("C2", "=B2*3"),
        ("A3", "Feb"),
        ("B3", "8"),
        ("C3", "=B3/2"),
    ] {
        assert!(
            book.dispatch(SkinIntent::EnterCell {
                at: at(sheet, address),
                text: text.into()
            })
            .accepted()
        );
    }
    for (kind, range, rows, headers, cats) in [
        ("column", "A1:C3", false, true, true),
        ("bar", "A1:C3", false, true, true),
        ("line", "A1:C3", true, true, true),
        ("area", "A1:C3", false, true, true),
        ("pie", "A1:B3", false, true, true),
        ("doughnut", "A1:C2", true, true, true),
        ("scatter", "B1:C3", false, true, true),
    ] {
        let command = create_command(&book, range, kind, rows, headers, cats);
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{kind}: {outcome:?}");
    }
    let before = book.host().charts(sheet).0;
    assert_eq!(before.len(), 7);
    assert_eq!(numbers(&before[2].plots[0].series[0].values), "2;6");
    assert_eq!(before[2].plots[0].series[0].name, "Jan");
    assert_eq!(
        before[6].plots[0].series[0].values,
        vec![Some(6.), Some(4.)]
    );
    let next = reopened(&mut book);
    let after = next.host().charts(sheet).0;
    assert_eq!(before, after);
    assert_eq!(next.host().charts(sheet).1, 0);
}

/// Invalid selections and stale commands cannot mutate state or history.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_49__creation_refusals_are_atomic() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let original = book.host().charts(sheet).0;
    let history = book.history_depth();
    let revision = book.host().revision();
    for (range, kind, rows, headers, cats) in [
        ("A1:C7", "pie", false, true, true),
        ("A1", "column", false, true, false),
        ("A1", "column", false, false, true),
        ("A1:C7", "unknown", false, true, true),
        ("A1:JX32768", "column", false, true, true),
    ] {
        let command = create_command(&book, range, kind, rows, headers, cats);
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, original);
    }
    let command = create_command(&book, "A1:C7", "column", false, true, true);
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "Z1"),
            text: "1".into()
        })
        .accepted()
    );
    let history = book.history_depth();
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.history_depth(), history);
    assert_eq!(book.host().charts(sheet).0, original);
}

/// New chart references and anchors compose with later structural edits through the retained passes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_49__created_chart_edits_and_row_insertion_save() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let command = create_command(&book, "A1:C7", "column", false, true, true);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let part = book.host().charts(sheet).0[6].part.clone();
    let command = calc_host::WorkbookCommand::ChartProperties {
        sheet,
        revision: book.host().revision().get(),
        part,
        title: Some("Sales & forecast".into()),
        set_title: true,
        legend: Some(false),
    };
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    assert!(
        book.dispatch(SkinIntent::EditAxis(
            calc_host::AxisEdit::new(
                sheet,
                calc_host::Axis::Rows,
                calc_host::AxisChange::Insert,
                1,
                2
            )
            .unwrap()
        ))
        .accepted()
    );
    let expected = book.host().charts(sheet).0[6].clone();
    let next = reopened(&mut book);
    assert_eq!(next.host().charts(sheet).0[6], expected);
    assert_eq!(expected.title.as_deref(), Some("Sales & forecast"));
    assert_eq!(expected.plots[0].series[0].values[0], Some(12.));
    let chart = next.host().model().definitions().charts(sheet)[6].clone();
    assert_eq!(
        chart.plots[0].series[0]
            .values
            .as_ref()
            .unwrap()
            .formula
            .as_deref(),
        // Excel quotes a sheet name only when it has to (dc-piw0.8, Q0 chart1.xml).
        Some("Data!$B$4:$B$9")
    );
}

/// The references of a chart made this session follow another name of their sheet, and the chart goes with its sheet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_49__a_new_chart_follows_a_renamed_sheet_and_goes_with_a_removed_one() {
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    assert!(
        book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
            sheet: None,
            change: calc_host::SheetChange::Add {
                name: "Other".into()
            }
        }))
        .accepted()
    );
    let sheet = book.host().sheets()[0].id();
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "A1"),
            text: "3".into()
        })
        .accepted()
    );
    let command = create_command(&book, "A1", "column", false, false, false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let charts = book.host().charts(sheet).0;
    let formulas = |book: &HostSession| -> Vec<String> {
        let held = book.host().model().definitions().charts(sheet).to_vec();
        held.into_iter().flat_map(|mut chart| chart.formulas_mut().map(|formula| formula.clone()).collect::<Vec<_>>()).collect()
    };
    let before = formulas(&book);
    assert!(!before.is_empty());
    let change = |book: &mut HostSession, change| {
        book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet { sheet: Some(sheet), change })).accepted()
    };
    assert!(change(&mut book, calc_host::SheetChange::Rename { name: "Renamed".into() }));
    let renamed: Vec<String> = before.iter().map(|formula| formula.replace("Sheet1!", "Renamed!")).collect();
    assert_ne!(renamed, before);
    assert_eq!(formulas(&book), renamed);
    let again = reopened(&mut book);
    assert_eq!((again.host().charts(sheet).0, formulas(&again)), (book.host().charts(sheet).0, renamed));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!((book.host().charts(sheet).0, formulas(&book)), (charts.clone(), before));

    assert!(change(&mut book, calc_host::SheetChange::Remove));
    assert_eq!(book.host().sheets().len(), 1);
    let again = reopened(&mut book);
    assert!(again.host().model().definitions().all_charts().next().is_none());
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(reopened(&mut book).host().charts(sheet).0, charts);
}

fn log_command(
    book: &HostSession,
    chart: usize,
    axis: u32,
    base: Option<&str>,
) -> calc_host::WorkbookCommand {
    let sheet = book.host().sheets()[0].id();
    calc_host::WorkbookCommand::ChartLogAxis {
        sheet,
        revision: book.host().revision().get(),
        part: book.host().charts(sheet).0[chart].part.clone(),
        axis,
        base: base.map(str::to_owned),
    }
}

/// A step of an axis that stands on zero is zero, whatever the sum of the steps before it leaves over.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__an_axis_passes_through_zero_itself() {
    let scale = calc_host::chart::ChartScale { minimum: -0.6, maximum: 1., step: 0.2, log_base: None, reversed: false };
    let ticks = scale.ticks();
    assert_eq!((ticks.len(), ticks[3]), (9, 0.));
}
/// Log scales, authored bounds, direction and automatic linear restoration use ordinary history.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_50__logarithmic_scale_history_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let id = before[0]
        .axes
        .iter()
        .find(|a| a.kind == "valAx")
        .unwrap()
        .id;
    let command = log_command(&book, 0, id, Some("10"));
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let command = axis_command(&book, 0, id, Some("1"), Some("1000"), None, true);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let after = book.host().charts(sheet).0;
    let axis = after[0].axes.iter().find(|a| a.id == id).unwrap();
    assert_eq!(axis.log_base.as_deref(), Some("10"));
    let scale = calc_host::chart::chart_scale(12., 40., Some(axis)).unwrap();
    assert_eq!(scale.ticks(), vec![1., 10., 100., 1000.]);
    assert!((scale.position(10.).unwrap() - 2. / 3.).abs() < 1e-12);
    assert!((scale.position(100.).unwrap() - 1. / 3.).abs() < 1e-12);
    assert_eq!(scale.position(0.), None);
    assert_eq!(scale.position(-5.), None);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert!(
        !book.host().charts(sheet).0[0]
            .axes
            .iter()
            .find(|a| a.id == id)
            .unwrap()
            .reversed
    );
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    let mut next = reopened(&mut book);
    assert_eq!(next.host().charts(sheet).0, after);
    let revision = next.host().revision();
    let history = next.history_depth();
    let command = type_command(&next, 0, "column", true);
    assert!(!next.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(next.host().revision(), revision);
    assert_eq!(next.history_depth(), history);
    assert_eq!(next.host().charts(sheet).0, after);
    let command = log_command(&next, 0, id, None);
    assert!(next.dispatch(SkinIntent::Command(command)).accepted());
    let command = axis_command(&next, 0, id, None, None, None, false);
    assert!(next.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(reopened(&mut next).host().charts(sheet).0, before);
}
/// Invalid logarithmic settings refuse atomically; scatter X/Y keep their own scales.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_50__logarithmic_invalid_and_scatter_axes() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let chart = book.host().charts(sheet).0[5].clone();
    let x = chart
        .axes
        .iter()
        .find(|a| a.position.as_deref() == Some("b"))
        .unwrap()
        .id;
    let y = chart
        .axes
        .iter()
        .find(|a| a.position.as_deref() == Some("l"))
        .unwrap()
        .id;
    let revision = book.host().revision();
    let history = book.history_depth();
    for base in ["1", "0", "-10", "1001", "NaN", "inf", ""] {
        let command = log_command(&book, 5, x, Some(base));
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
    }
    let command = log_command(&book, 5, x, Some("2"));
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let command = log_command(&book, 5, y, Some("10"));
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let after = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    for min in ["0", "-1"] {
        let command = axis_command(&book, 5, x, Some(min), Some("100"), None, false);
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, after);
    }
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
}
/// A newly created chart saves logarithmic scaling and filters only the impossible values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_50__new_log_chart_and_positive_extents() {
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = book.host().sheets()[0].id();
    for (address, text) in [
        ("A1", "1"),
        ("A2", "10"),
        ("A3", "100"),
        ("A4", "0"),
        ("A5", "-5"),
    ] {
        assert!(
            book.dispatch(SkinIntent::EnterCell {
                at: at(sheet, address),
                text: text.into()
            })
            .accepted()
        );
    }
    let command = create_command(&book, "A1:A5", "line", false, false, false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let command = log_command(&book, 0, 2, Some("10"));
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let after = book.host().charts(sheet).0;
    assert_eq!(
        calc_host::chart::plot_scale_range(&after[0].plots[0], true).unwrap(),
        (1., 100.)
    );
    assert_eq!(
        after[0].plots[0].series[0].values,
        vec![Some(1.), Some(10.), Some(100.), Some(0.), Some(-5.)]
    );
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
    let mut p = after[0].plots[0].clone();
    p.stacked = true;
    assert!(calc_host::chart::plot_scale_range(&p, true).is_err());
}

/// One created combination has live linked sources, two reciprocal pairs and independent scales.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_51__create_combination_axes_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let command = create_command(&book, "A1:C7", "combo", false, true, true);
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let charts = book.host().charts(sheet).0;
    let c = &charts[6];
    assert!(calc_host::chart::combination_supported(c));
    assert_eq!(c.axes.len(), 4);
    assert_eq!(c.plots.len(), 2);
    assert_eq!(c.plots[0].kind, ChartKind::Column);
    assert_eq!(c.plots[1].kind, ChartKind::Line);
    assert_eq!(c.plots[0].series[0].name, "North");
    assert_eq!(c.plots[1].series[0].name, "South");
    assert_eq!(&charts[..6], before);
    let command = axis_command(&book, 6, 2, None, Some("50"), Some("10"), false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let command = axis_command(&book, 6, 4, None, Some("200"), Some("50"), false);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let chart = book.host().charts(sheet).0[6].clone();
    assert_eq!(
        calc_host::chart::category_scale(&chart, &chart.plots[0])
            .unwrap()
            .maximum,
        50.
    );
    assert_eq!(
        calc_host::chart::category_scale(&chart, &chart.plots[1])
            .unwrap()
            .maximum,
        200.
    );
    let command = log_command(&book, 6, 4, Some("10"));
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let after = book.host().charts(sheet).0;
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(
        book.host().charts(sheet).0[6]
            .axes
            .iter()
            .find(|a| a.id == 4)
            .unwrap()
            .log_base,
        None
    );
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "C2"),
            text: "125".into()
        })
        .accepted()
    );
    assert_eq!(
        book.host().charts(sheet).0[6].plots[1].series[0].values[0],
        Some(125.)
    );
    assert!(
        book.dispatch(SkinIntent::EditAxis(
            calc_host::AxisEdit::new(
                sheet,
                calc_host::Axis::Rows,
                calc_host::AxisChange::Insert,
                1,
                2
            )
            .unwrap()
        ))
        .accepted()
    );
    let after = book.host().charts(sheet).0;
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
}
/// A one-series combination cannot silently become a different type or change history.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_51__combination_selection_refuses_atomically() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    let command = create_command(&book, "A1:B7", "combo", false, true, true);
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
    assert_eq!(book.host().charts(sheet).0, before);
    let command = type_command(&book, 0, "combo", false);
    assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().revision(), revision);
    assert_eq!(book.history_depth(), history);
}

/// Legend placement is an ordinary retained property across history, saving and invalid input.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_52__legend_placement_history_and_saved_reopening() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    for position in ["l", "t", "b", "tr", "r"] {
        let before = book.host().charts(sheet).0;
        let command = calc_host::WorkbookCommand::ChartLegend {
            sheet,
            revision: book.host().revision().get(),
            part: before[0].part.clone(),
            position: position.into(),
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let after = book.host().charts(sheet).0;
        assert_eq!(after[0].legend.as_deref(), Some(position));
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(book.host().charts(sheet).0, before);
        assert!(book.dispatch(SkinIntent::Redo).accepted());
        assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
    }
    let before = book.host().charts(sheet).0;
    let revision = book.host().revision();
    let history = book.history_depth();
    for (rev, position) in [
        (revision.get(), "unknown"),
        (revision.get().saturating_sub(1), "l"),
    ] {
        let command = calc_host::WorkbookCommand::ChartLegend {
            sheet,
            revision: rev,
            part: before[0].part.clone(),
            position: position.into(),
        };
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, before);
    }
}

/// RGB series styles retain data, use one history entry, and survive the real XLSX writer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_58__series_rgb_history_save_and_automatic() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    for index in 0..6 {
        let original = book.host().charts(sheet).0;
        let command = calc_host::WorkbookCommand::ChartSeriesStyle {
            sheet,
            revision: book.host().revision().get(),
            part: original[index].part.clone(),
            plot: 0,
            series: 0,
            fill: Some("#123abc".into()),
        };
        let history = book.history_depth();
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{outcome:?}");
        assert_eq!(book.history_depth(), (history.0 + 1, 0));
        let mut expected = original.clone();
        expected[index].plots[0].series[0].color = "123ABC".into();
        expected[index].plots[0].series[0].explicit_color = true;
        assert_eq!(book.host().charts(sheet).0, expected);
        assert_eq!(reopened(&mut book).host().charts(sheet).0, expected);
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(book.host().charts(sheet).0, original);
        assert!(book.dispatch(SkinIntent::Redo).accepted());
        assert_eq!(book.host().charts(sheet).0, expected);
        let command = calc_host::WorkbookCommand::ChartSeriesStyle {
            sheet,
            revision: book.host().revision().get(),
            part: original[index].part.clone(),
            plot: 0,
            series: 0,
            fill: if index % 2 == 0 {
                Some("  aUtOmAtIc  ".into())
            } else {
                None
            },
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let reset = book.host().charts(sheet).0;
        assert!(!reset[index].plots[0].series[0].explicit_color);
        assert_eq!(
            reset[index].plots[0].series[0].color,
            reset[index].palette[0]
        );
        assert_eq!(reopened(&mut book).host().charts(sheet).0, reset);
    }
    let before = book.host().charts(sheet).0;
    let history = book.history_depth();
    let revision = book.host().revision();
    for (plot, series, color, rev) in [
        (0, 0, "#12", revision.get()),
        (0, 0, "red", revision.get()),
        (0, 0, "##123456", revision.get()),
        (99, 0, "123456", revision.get()),
        (0, 99, "123456", revision.get()),
        (0, 0, "123456", revision.get() + 1),
    ] {
        let command = calc_host::WorkbookCommand::ChartSeriesStyle {
            sheet,
            revision: rev,
            part: before[0].part.clone(),
            plot,
            series,
            fill: Some(color.into()),
        };
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().charts(sheet).0, before);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().revision(), revision);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_58__unsaved_added_series_accepts_colour() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let command = series_command(
        &book,
        0,
        None,
        Some("Revenue"),
        Some("Data!A2:A7"),
        Some("Data!C2:C7"),
        false,
    );
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let before = book.host().charts(sheet).0;
    let id = book.host().model().definitions().charts(sheet)[0].plots[0]
        .series
        .last()
        .unwrap()
        .index;
    let command = calc_host::WorkbookCommand::ChartSeriesStyle {
        sheet,
        revision: book.host().revision().get(),
        part: before[0].part.clone(),
        plot: 0,
        series: id,
        fill: Some("123ABC".into()),
    };
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let after = book.host().charts(sheet).0;
    assert_eq!(after[0].plots[0].series.last().unwrap().color, "123ABC");
    assert_eq!(reopened(&mut book).host().charts(sheet).0, after);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_59__chart_text_defaults_history_saved_reopening_and_refusals() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let before = book.host().charts(sheet).0;
    let style = calc_doc_model::ChartTextStyle {
        family: Some("Arial & Test".into()),
        size: Some(1350),
        bold: Some(true),
        italic: Some(true),
        color: Some("#123abc".into()),
    };
    let command = calc_host::WorkbookCommand::ChartTextStyle {
        sheet,
        revision: book.host().revision().get(),
        part: before[0].part.clone(),
        style,
    };
    let outcome = book.dispatch(SkinIntent::Command(command));
    assert!(outcome.accepted(), "{outcome:?}");
    let after = book.host().charts(sheet).0;
    let mut expected = before.clone();
    expected[0].text_style = calc_doc_model::ChartTextStyle {
        family: Some("Arial & Test".into()),
        size: Some(1350),
        bold: Some(true),
        italic: Some(true),
        color: Some("123ABC".into()),
    };
    assert_eq!(after, expected);
    assert_eq!(reopened(&mut book).host().charts(sheet).0, expected);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(book.host().charts(sheet).0, after);
    let revision = book.host().revision();
    let history = book.history_depth();
    for style in [
        calc_doc_model::ChartTextStyle {
            size: Some(0),
            ..Default::default()
        },
        calc_doc_model::ChartTextStyle {
            size: Some(40901),
            ..Default::default()
        },
        calc_doc_model::ChartTextStyle {
            family: Some("bad\nfont".into()),
            ..Default::default()
        },
        calc_doc_model::ChartTextStyle {
            color: Some("red".into()),
            ..Default::default()
        },
    ] {
        let command = calc_host::WorkbookCommand::ChartTextStyle {
            sheet,
            revision: revision.get(),
            part: before[0].part.clone(),
            style,
        };
        assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
        assert_eq!(book.host().revision(), revision);
        assert_eq!(book.history_depth(), history);
        assert_eq!(book.host().charts(sheet).0, after);
    }
    let command = calc_host::WorkbookCommand::ChartTextStyle {
        sheet,
        revision: revision.get(),
        part: before[0].part.clone(),
        style: Default::default(),
    };
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    assert_eq!(book.host().charts(sheet).0, before);
    assert_eq!(reopened(&mut book).host().charts(sheet).0, before);
    let command = create_command(&book, "A1:C7", "combo-area-column", false, true, true);
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let fresh = book.host().charts(sheet).0.last().unwrap().clone();
    let command = calc_host::WorkbookCommand::ChartTextStyle {
        sheet,
        revision: book.host().revision().get(),
        part: fresh.part,
        style: calc_doc_model::ChartTextStyle {
            family: Some("Arial".into()),
            size: Some(1800),
            color: Some("#234567".into()),
            bold: Some(true),
            italic: Some(false),
        },
    };
    assert!(book.dispatch(SkinIntent::Command(command)).accepted());
    let styled = book.host().charts(sheet).0;
    assert_eq!(styled.last().unwrap().text_style.size, Some(1800));
    assert_eq!(reopened(&mut book).host().charts(sheet).0, styled);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
/// The plots of a created combination are in the order Excel writes them: area, bar, line (UI30 P9).
fn dc_971p_59__all_category_combination_orders_and_selected_plot_conversion() {
    for (kind, first, second) in [
        ("combo", ChartKind::Column, ChartKind::Line),
        ("combo-column-area", ChartKind::Area, ChartKind::Column),
        ("combo-line-column", ChartKind::Column, ChartKind::Line),
        ("combo-line-area", ChartKind::Area, ChartKind::Line),
        ("combo-area-column", ChartKind::Area, ChartKind::Column),
        ("combo-area-line", ChartKind::Area, ChartKind::Line),
    ] {
        let mut book = session();
        let sheet = book.host().sheets()[0].id();
        let command = create_command(&book, "A1:C7", kind, false, true, true);
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{kind}: {outcome:?}");
        let after = book.host().charts(sheet).0;
        assert_eq!(after[6].plots[0].kind, first);
        assert_eq!(after[6].plots[1].kind, second);
        assert!(calc_host::chart::combination_supported(&after[6]));
        let loaded = reopened(&mut book);
        assert_eq!(loaded.host().charts(sheet).0, after);
        book = loaded;
        let replacement = match first {
            ChartKind::Column => {
                if second == ChartKind::Line {
                    "area"
                } else {
                    "line"
                }
            }
            ChartKind::Line => {
                if second == ChartKind::Area {
                    "column"
                } else {
                    "area"
                }
            }
            _ => {
                if second == ChartKind::Column {
                    "line"
                } else {
                    "column"
                }
            }
        };
        let command = calc_host::WorkbookCommand::ChartType {
            sheet,
            revision: book.host().revision().get(),
            part: after[6].part.clone(),
            plot: 0,
            kind: replacement.into(),
            stacked: false,
        };
        let outcome = book.dispatch(SkinIntent::Command(command));
        assert!(outcome.accepted(), "{kind}->{replacement}: {outcome:?}");
        let converted = book.host().charts(sheet).0;
        assert_ne!(converted[6].plots[0].kind, first);
        assert_eq!(converted[6].plots[1], after[6].plots[1]);
        assert_eq!(converted[6].axes, after[6].axes);
        assert_eq!(reopened(&mut book).host().charts(sheet).0, converted);
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(book.host().charts(sheet).0, after);
        assert!(book.dispatch(SkinIntent::Redo).accepted());
        assert_eq!(book.host().charts(sheet).0, converted);
        let secondary = converted[6]
            .plots
            .iter()
            .position(|p| p.axis_ids == [3, 4])
            .expect("one plot is on the secondary axes") as u32;
        let history = book.history_depth();
        let revision = book.host().revision();
        for (name, stacked) in [("bar", false), ("column", true)] {
            let command = calc_host::WorkbookCommand::ChartType {
                sheet,
                revision: revision.get(),
                part: converted[6].part.clone(),
                plot: secondary,
                kind: name.into(),
                stacked,
            };
            assert!(!book.dispatch(SkinIntent::Command(command)).accepted());
            assert_eq!(book.host().charts(sheet).0, converted);
            assert_eq!(book.history_depth(), history);
            assert_eq!(book.host().revision(), revision);
        }
    }
}

/// dc-zjsg.13 (dz2): Excel 16.0's automatic value axis (minimum, maximum, major unit) for the 58 charts of lane ww4's
/// axis run (2026-11-22; docs/plan/windows-evidence/ww4-chart-axis/chart-axis.json holds the 129 readings that
/// differed from DNA Calc's rule of then; the other readings of the same charts matched it and are its values here). Each chart is made as the page makes one: the values entered in column A, a chart created over them, its
/// frame set to 360 pt by the measured height and its text to the measured size; the scale is the one the painter
/// and `Axis.MajorUnit` read. Radar charts (not offered by chart creation) reuse a made chart's view as a radar.
/// ww4's one scatter reading (minimum 0 for values -3 to 10) fits no reading of its data and is left out.
/// Excel's bar charts of five values without a legend: the largest value whose axis still has steps of 2 (Excel
/// 16.0.20625, 23 December 2026, dc-zjsg.6).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[allow(non_snake_case)]
fn dc_zjsg_6__the_steps_of_a_bar_charts_axis_follow_its_width_and_font() {
    use calc_host::chart::{fitted_axis, AxisFit};
    for (width, height, font, largest) in [
        (200., 216., 9., 9.523), (280., 216., 9., 13.332), (360., 216., 9., 17.143), (480., 216., 9., 19.047),
        (720., 216., 9., 19.047), (360., 216., 10., 15.236), (360., 216., 14., 11.427), (480., 216., 10., 19.047),
        (480., 216., 14., 15.236), (720., 216., 14., 19.047), (360., 360., 9., 17.143), (480., 288., 9., 19.047),
    ] {
        let step = |value: f64| fitted_axis(0., value, AxisFit::for_plot(&ChartKind::Bar, Some((width, height)), font)).2;
        assert_eq!((step(largest - 0.01), step(largest + 0.01)), (2., 5.), "{width} x {height}, {font}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dz2_dc_zjsg_13__automatic_value_axes_match_excels_ww4_readings() {
    #[rustfmt::skip]
    let cases: &[(&str, &str, &[f64], f64, f64, [f64; 3])] = &[
        ("area-high_84_100_area", "area", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("area-high_90_100_area", "area", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("bar-high_84_100_bar", "bar", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("bar-high_90_100_bar", "bar", &[90.0, 100.0], 216.0, 10.0, [85.0, 105.0, 5.0]),
        ("bar-pos_1_14_bar", "bar", &[10.0, 12.0, 9.0, 11.0, 14.0], 216.0, 10.0, [0.0, 15.0, 5.0]),
        ("bar-strad_3_10_bar", "bar", &[-3.0, 10.0], 216.0, 10.0, [-5.0, 15.0, 5.0]),
        ("column-high_90_100_h100", "column", &[90.0, 100.0], 100.0, 10.0, [85.0, 105.0, 5.0]),
        ("column-pos_1_14_h100", "column", &[10.0, 12.0, 9.0, 11.0, 14.0], 100.0, 10.0, [0.0, 15.0, 5.0]),
        ("column-pos_1_22_h100", "column", &[1.0, 22.0], 100.0, 10.0, [0.0, 30.0, 10.0]),
        ("column-pos_1_40_h100", "column", &[1.0, 40.0], 100.0, 10.0, [0.0, 60.0, 20.0]),
        ("column-high_90_100_h130", "column", &[90.0, 100.0], 130.0, 10.0, [85.0, 105.0, 5.0]),
        ("column-pos_1_14_h130", "column", &[10.0, 12.0, 9.0, 11.0, 14.0], 130.0, 10.0, [0.0, 15.0, 5.0]),
        ("column-pos_1_40_h130", "column", &[1.0, 40.0], 130.0, 10.0, [0.0, 50.0, 10.0]),
        ("column-high_90_100_h165", "column", &[90.0, 100.0], 165.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-pos_1_14_fs12", "column", &[10.0, 12.0, 9.0, 11.0, 14.0], 165.0, 12.0, [0.0, 15.0, 5.0]),
        ("column-pos_1_14_fs16", "column", &[10.0, 12.0, 9.0, 11.0, 14.0], 165.0, 16.0, [0.0, 15.0, 5.0]),
        ("column-high_90_100_h200", "column", &[90.0, 100.0], 200.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-pos_1_18_h200", "column", &[1.0, 18.0], 200.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-const_0", "column", &[0.0, 0.0], 216.0, 10.0, [0.0, 1.0, 0.1]),
        ("column-high_8334", "column", &[83.34, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("column-high_84_100", "column", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("column-high_84_100_column", "column", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("column-high_90_100", "column", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-high_90_100_column", "column", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-high_90_100_h216", "column", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-high_95_100", "column", &[95.0, 100.0], 216.0, 10.0, [92.0, 101.0, 1.0]),
        ("column-high_99_100", "column", &[99.0, 100.0], 216.0, 10.0, [98.4, 100.2, 0.2]),
        ("column-neg_100_90", "column", &[-100.0, -90.0], 216.0, 10.0, [-102.0, -84.0, 2.0]),
        ("column-pos_0_19", "column", &[0.0, 19.0], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-pos_0_19.04", "column", &[0.0, 19.04], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-pos_0_9.5", "column", &[0.0, 9.5], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("column-pos_0_9.51", "column", &[0.0, 9.51], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("column-pos_0_9.52", "column", &[0.0, 9.52], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("column-pos_1_18", "column", &[1.0, 18.0], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-pos_1_18_h216", "column", &[1.0, 18.0], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-high_90_100_h260", "column", &[90.0, 100.0], 260.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-pos_1_18_h260", "column", &[1.0, 18.0], 260.0, 10.0, [0.0, 20.0, 2.0]),
        ("column-high_90_100_h360", "column", &[90.0, 100.0], 360.0, 10.0, [84.0, 102.0, 2.0]),
        ("column-pos_1_18_h360", "column", &[1.0, 18.0], 360.0, 10.0, [0.0, 20.0, 2.0]),
        ("line-const_0", "line", &[0.0, 0.0], 216.0, 10.0, [0.0, 1.0, 0.1]),
        ("line-high_8334", "line", &[83.34, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("line-high_84_100", "line", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("line-high_84_100_line", "line", &[84.0, 100.0], 216.0, 10.0, [75.0, 105.0, 5.0]),
        ("line-high_90_100", "line", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("line-high_90_100_line", "line", &[90.0, 100.0], 216.0, 10.0, [84.0, 102.0, 2.0]),
        ("line-high_95_100", "line", &[95.0, 100.0], 216.0, 10.0, [92.0, 101.0, 1.0]),
        ("line-high_99_100", "line", &[99.0, 100.0], 216.0, 10.0, [98.4, 100.2, 0.2]),
        ("line-neg_100_90", "line", &[-100.0, -90.0], 216.0, 10.0, [-102.0, -84.0, 2.0]),
        ("line-pos_0_19", "line", &[0.0, 19.0], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("line-pos_0_19.04", "line", &[0.0, 19.04], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("line-pos_0_9.5", "line", &[0.0, 9.5], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("line-pos_0_9.51", "line", &[0.0, 9.51], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("line-pos_0_9.52", "line", &[0.0, 9.52], 216.0, 10.0, [0.0, 10.0, 1.0]),
        ("line-pos_1_18", "line", &[1.0, 18.0], 216.0, 10.0, [0.0, 20.0, 2.0]),
        ("radar-high_84_100_radar", "radar", &[84.0, 100.0], 216.0, 10.0, [75.0, 100.0, 5.0]),
        ("radar-high_90_100_radar", "radar", &[90.0, 100.0], 216.0, 10.0, [85.0, 100.0, 5.0]),
        ("radar-pos_1_14_radar", "radar", &[10.0, 12.0, 9.0, 11.0, 14.0], 216.0, 10.0, [0.0, 14.0, 2.0]),
        ("radar-strad_3_10_radar", "radar", &[-3.0, 10.0], 216.0, 10.0, [-4.0, 10.0, 2.0]),
    ];
    let mut wrong = Vec::new();
    for (id, kind, values, height, font, excel) in cases {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
        let mut book =
            HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let sheet = book.host().sheets()[0].id();
        for (row, value) in values.iter().enumerate() {
            let at = CellKey::new(sheet, row as u32 + 1, 1).unwrap();
            let text = format!("{value}");
            assert!(
                book.dispatch(SkinIntent::EnterCell { at, text }).accepted(),
                "{id}"
            );
        }
        let area = calc_host::value::GridArea::new(
            CellKey::new(sheet, 1, 1).unwrap(),
            CellKey::new(sheet, values.len() as u32, 1).unwrap(),
        )
        .unwrap();
        let made = if *kind == "radar" { "column" } else { kind };
        let command = calc_host::WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area,
            kind: made.into(),
            rows: false,
            headers: false,
            categories: false,
        };
        assert!(
            book.dispatch(SkinIntent::Command(command)).accepted(),
            "{id}"
        );
        let part = book.host().charts(sheet).0[0].part.clone();
        let points = calc_host::Points::new;
        let frame = calc_host::WorkbookCommand::ChartFrame {
            sheet,
            revision: book.host().revision().get(),
            part: part.clone(),
            name: None,
            place: Some([points(0.), points(0.), points(360.), points(*height)]),
        };
        assert!(book.dispatch(SkinIntent::Command(frame)).accepted(), "{id}");
        let style = calc_host::WorkbookCommand::ChartTextStyle {
            sheet,
            revision: book.host().revision().get(),
            part,
            style: calc_doc_model::ChartTextStyle {
                size: Some((font * 100.) as u32),
                ..Default::default()
            },
        };
        assert!(book.dispatch(SkinIntent::Command(style)).accepted(), "{id}");
        let mut view = book.host().charts(sheet).0.remove(0);
        if *kind == "radar" {
            view.plots[0].kind = ChartKind::Radar;
        }
        // ww4 did not record the legends. Excel gives such a bar chart 8 steps without one (23 December 2026,
        // dc-zjsg.6) and gave these 7, which is the width left beside a legend on the right.
        view.legend = (*kind == "bar").then(|| "r".into());
        let scale = calc_host::chart::category_scale(&view, &view.plots[0]).unwrap();
        let ours = [scale.minimum, scale.maximum, scale.step];
        if ours.map(f64::to_bits) != excel.map(f64::to_bits) {
            wrong.push(format!("{id}: ours {ours:?}, Excel {excel:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

/// dc-zjsg.6 (dz2): Excel writes an Excel 2016 chart's data as `<cx:f>_xlchart.v1.N</cx:f>`, a hidden workbook name
/// holding the reference, often with no cached points (18 of the 19 chartex parts of the local corpus).
/// chartex-names.xlsx (make-chart-kinds.py's second output) is chart-kinds.xlsx in that form: each chart's values are
/// the cells' through the names, follow an edit of a cell, and follow the cells when a row is inserted above them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dz2_dc_zjsg_6__chartex_data_through_excels_hidden_names_follows_the_cells() {
    use calc_doc_model::{Axis, AxisChange, AxisEdit};
    let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chartex-names.xlsx");
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    let mut book =
        HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    let sheet = book.host().sheets()[0].id();
    let waterfall = |book: &HostSession| {
        let views = book.host().charts(sheet).0;
        let chartex: Vec<_> = views
            .iter()
            .flat_map(|v| &v.plots)
            .filter(|p| {
                matches!(
                    p.kind,
                    ChartKind::Waterfall
                        | ChartKind::Funnel
                        | ChartKind::Treemap
                        | ChartKind::Sunburst
                        | ChartKind::BoxWhisker
                        | ChartKind::Histogram
                )
            })
            .collect();
        assert_eq!(chartex.len(), 7, "the seven Excel 2016 charts are read");
        assert!(
            chartex
                .iter()
                .flat_map(|p| &p.series)
                .all(|s| !s.cached && !s.values.is_empty()),
            "every series is read through its name, none from a cache"
        );
        let plot = chartex
            .iter()
            .find(|p| p.kind == ChartKind::Waterfall)
            .unwrap();
        (plot.series[0].name.clone(), plot.series[0].values.clone())
    };
    let change = |values: [f64; 5]| values.map(Some).to_vec();
    assert_eq!(
        waterfall(&book),
        ("Change".to_owned(), change([10., -3., 4., -2., 9.]))
    );
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "F2"),
            text: "20".into()
        })
        .accepted()
    );
    assert_eq!(waterfall(&book).1, change([20., -3., 4., -2., 9.]));
    let edit = AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 2, 1).unwrap();
    assert!(book.dispatch(SkinIntent::EditAxis(edit)).accepted());
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(sheet, "F2"),
            text: "99".into()
        })
        .accepted()
    );
    assert_eq!(waterfall(&book).1, change([20., -3., 4., -2., 9.]));
}

/// A value axis linked to its source writes numbers as the first cell of its series does, also when that format changes
/// (Excel 16.0.20729, 28 December 2026: 16 000 beside cells of `#,##0`).
#[test]
fn dc_5rokn__a_linked_value_axis_takes_the_number_format_of_the_cells() {
    let mut book = session();
    let sheet = book.host().sheets()[0].id();
    let format = |book: &HostSession| book.host().charts(sheet).0[0].linked_formats.values().cloned().collect::<Vec<_>>();
    assert!(format(&book).is_empty());
    let patch = calc_host::FormatPatch { number_format: Some("#,##0".into()), ..Default::default() };
    let areas = vec![calc_host::value::GridArea::cell(at(sheet, "B2"))];
    assert!(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::FormatCells { areas, patch })).accepted());
    assert_eq!(format(&book), ["#,##0"]);
}
