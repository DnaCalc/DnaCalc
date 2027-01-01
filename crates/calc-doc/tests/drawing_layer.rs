//! dc-zjsg.1: the drawing layer in the document model. The fixture (tests/fixtures/drawing,
//! written by make-drawing-fixture.py) holds an auto shape, a text box, a picture, a connector
//! glued to two shapes, a group of two and a diagram frame the model does not hold. Reading
//! gives each its fields; an untouched save keeps every drawing part byte for byte; a new shape
//! is appended after the stored anchors, which are never rewritten.

#![allow(non_snake_case)]

mod cdoc_m1_1_support;

use calc_doc::model::value::SheetId;
use calc_doc::model::{
    ChartAnchor, DrawingPoint, Shape, ShapeColour, ShapeConnection, ShapeFill, ShapeKind, ShapeTextRun,
    WorkbookOp,
};
use cdoc_m1_1_support::d1::*;

const WORKBOOK: &[u8] = include_bytes!("fixtures/drawing/drawing-layer.xlsx");
const CHARTS: &[u8] = include_bytes!("../../calc-host/tests/fixtures/dc_6yw/charts.xlsx");

fn first_sheet(loaded: &calc_doc::LoadedWorkbook) -> SheetId {
    loaded.sheets()[0].id()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_1__every_object_kind_reads_with_its_fields() {
    let loaded = load(WORKBOOK);
    let read = loaded.sheets()[0].shapes();
    // The diagram frame is kept in the package, counted, not modelled.
    assert_eq!(read.unread, 1);
    let kinds: Vec<_> = read
        .shapes
        .iter()
        .map(|s| (s.id, s.name.as_str(), s.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            (2, "Rectangle 1", ShapeKind::Shape),
            (3, "TextBox 2", ShapeKind::TextBox),
            (4, "Picture 3", ShapeKind::Picture),
            (5, "Straight Arrow Connector 4", ShapeKind::Connector),
            (6, "Group 5", ShapeKind::Group),
        ]
    );
    let [rect, text_box, picture, connector, group] = &read.shapes[..] else {
        panic!("five objects")
    };
    assert_eq!(rect.geometry.as_deref(), Some("roundRect"));
    assert_eq!(rect.fill, ShapeFill::Solid(ShapeColour::Rgb(0xFF8000)));
    assert_eq!(rect.line.weight, Some(19050));
    assert_eq!(
        rect.line.colour,
        Some(ShapeColour::Scheme("accent2".into()))
    );
    assert_eq!(rect.line.dash.as_deref(), Some("dash"));
    assert_eq!(rect.offset, (609600, 190500));
    assert_eq!(rect.extent, (1219200, 571500));
    assert_eq!(
        rect.text.as_deref(),
        Some(&["Hello shape".to_owned(), String::new()][..])
    );
    assert_eq!(
        rect.anchor,
        ChartAnchor::TwoCell {
            from: DrawingPoint {
                column: 1,
                column_offset: 0,
                row: 1,
                row_offset: 0
            },
            to: DrawingPoint {
                column: 3,
                column_offset: 0,
                row: 4,
                row_offset: 0
            },
        }
    );
    // The text body's properties (dc-zjsg.2): bodyPr anchor, the paragraphs' algn, the first run's font.
    assert_eq!(rect.body.anchor.as_deref(), Some("ctr"));
    assert_eq!(rect.body.alignment, [Some("ctr".to_owned()), None]);
    assert_eq!((rect.body.size, rect.body.bold, rect.body.italic), (Some(1100), true, false));
    assert_eq!(text_box.body.wrap.as_deref(), Some("square"));
    assert_eq!(text_box.body.left_inset, None);
    assert_eq!(text_box.edit_as.as_deref(), Some("oneCell"));
    assert_eq!(text_box.fill, ShapeFill::None);
    assert_eq!(
        text_box.text.as_deref(),
        Some(&["a & b < c".to_owned()][..])
    );
    assert_eq!(picture.picture.as_deref(), Some("rId1"));
    assert!(matches!(
        picture.anchor,
        ChartAnchor::OneCell {
            width: 952500,
            height: 952500,
            ..
        }
    ));
    assert_eq!(connector.begin, Some(ShapeConnection { shape: 2, site: 3 }));
    assert_eq!(connector.end, Some(ShapeConnection { shape: 3, site: 1 }));
    assert!(connector.flip_vertical);
    assert_eq!(connector.geometry.as_deref(), Some("straightConnector1"));
    assert!(matches!(
        group.anchor,
        ChartAnchor::Absolute {
            x: 5715000,
            y: 190500,
            ..
        }
    ));
    let [oval, hidden] = &group.children[..] else {
        panic!("two children")
    };
    assert_eq!((oval.name.as_str(), oval.rotation), ("Oval 6", 5400000));
    assert!(hidden.hidden);
    // The model root holds the same objects for the document's sheet.
    let sheet = first_sheet(&loaded);
    assert_eq!(loaded.model().definitions().shapes(sheet), &read.shapes[..]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_1__an_untouched_save_keeps_the_drawing_parts_byte_for_byte() {
    for (name, bytes) in [("shapes", WORKBOOK), ("charts", CHARTS)] {
        let saved = save_untouched(bytes);
        for part_name in [
            "xl/drawings/drawing1.xml",
            "xl/drawings/_rels/drawing1.xml.rels",
            "xl/media/image1.png",
        ] {
            assert_eq!(
                part(&saved, part_name),
                part(bytes, part_name),
                "{name} {part_name}"
            );
        }
    }
    let loaded = load(CHARTS);
    assert!(loaded.sheets().iter().all(|s| s.shapes().shapes.is_empty()));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_oxh8w_3__retains_imported_chart_filters_across_edits() {
    const CHART_PART: &str = "xl/charts/chart1.xml";
    const SOURCE: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
        xmlns:c15="http://schemas.microsoft.com/office/drawing/2012/chart" xmlns:q="urn:visible">
        <c:chart><c:plotArea><c:barChart>
            <c:barDir val="col"/><c:grouping val="clustered"/>
            <c:ser><c:idx val="7"/><c:order val="0"/><c:tx><c:v>First</c:v></c:tx>
                <c:extLst><c:ext uri="visible"><q:visibleStyle/></c:ext></c:extLst></c:ser>
            <c:ser><c:idx val="12"/><c:order val="2"/><c:tx><c:v>Last</c:v></c:tx></c:ser>
            <c:extLst xmlns:q="urn:filtered"><c:ext uri="{02D57815-91ED-43cb-92C2-25804820EDAC}">
                <c15:filteredBarSeries>
                    <c15:ser><c:idx val="3"/><c:order val="1"/><c:tx><c:v>Middle</c:v></c:tx>
                        <c:extLst><c:ext uri="filtered"><q:filteredStyle/></c:ext></c:extLst></c15:ser>
                </c15:filteredBarSeries>
            </c:ext><c:ext uri="keep"><q:otherStyle/></c:ext></c:extLst>
        </c:barChart></c:plotArea></c:chart>
    </c:chartSpace>"#;
    let bytes = replace_part(CHARTS, CHART_PART, SOURCE.as_bytes());
    let loaded = load(&bytes);
    let find_chart = |loaded: &calc_doc::LoadedWorkbook| {
        loaded.model().definitions().all_charts().find_map(|(sheet, charts)| {
            let index = charts.iter().position(|chart| chart.part == CHART_PART)?;
            Some((sheet, index))
        }).expect("fixture chart")
    };
    let check_series = |chart: &calc_doc::model::Chart| {
        let series: Vec<_> = chart.plots[0].series.iter().map(|series| {
            (series.index, series.filtered, series.name.as_ref().unwrap().cache[0].as_deref().unwrap())
        }).collect();
        assert_eq!(series, [(7, false, "First"), (3, true, "Middle"), (12, false, "Last")]);
    };
    let (sheet, index) = find_chart(&loaded);
    check_series(&loaded.model().definitions().charts(sheet)[index]);
    let model = edited(&loaded, vec![WorkbookOp::SetCell {
        at: cdoc_m1_1_support::d1::at(sheet, "H24"),
        input: number(4.0),
    }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(part_text(&saved, CHART_PART), SOURCE);

    let mut charts = loaded.model().definitions().charts(sheet).to_vec();
    charts[index].title = Some("Filtered chart".into());
    let model = edited(&loaded, vec![WorkbookOp::SetCharts { sheet, charts }]);
    let (saved, _) = save_model(&loaded, &model);
    let reloaded = load(&saved);
    let (sheet, index) = find_chart(&reloaded);
    let chart = &reloaded.model().definitions().charts(sheet)[index];
    assert_eq!(chart.title.as_deref(), Some("Filtered chart"));
    check_series(chart);

    let mut charts = reloaded.model().definitions().charts(sheet).to_vec();
    charts[index].plots[0].series[0].filtered = true;
    charts[index].plots[0].series[1].filtered = false;
    let model = edited(&reloaded, vec![WorkbookOp::SetCharts { sheet, charts }]);
    let (saved, _) = save_model(&reloaded, &model);
    let reloaded = load(&saved);
    let (sheet, index) = find_chart(&reloaded);
    let series = &reloaded.model().definitions().charts(sheet)[index].plots[0].series;
    assert_eq!(series.iter().map(|entry| (entry.index, entry.filtered)).collect::<Vec<_>>(),
        [(7, true), (3, false), (12, false)]);
    let xml = calc_doc::XmlPart::from_bytes(CHART_PART, part(&saved, CHART_PART).unwrap());
    let mut reader = xml.reader();
    let mut preserved = std::collections::BTreeSet::new();
    while let Some(event) = reader.next_event().unwrap() {
        if let calc_doc::XmlEvent::Start(element) = event {
            for (namespace, name) in [
                ("urn:visible", "visibleStyle"),
                ("urn:filtered", "filteredStyle"),
                ("urn:filtered", "otherStyle"),
            ] {
                if element.name.is(namespace, name) {
                    preserved.insert(name);
                }
            }
        }
    }
    assert_eq!(preserved, std::collections::BTreeSet::from(["visibleStyle", "filteredStyle", "otherStyle"]));
}

fn new_shape(id: u32) -> Shape {
    let mut shape = Shape::new(
        id,
        "Rectangle 9".into(),
        ShapeKind::Shape,
        ChartAnchor::TwoCell {
            from: DrawingPoint {
                column: 8,
                column_offset: 0,
                row: 8,
                row_offset: 0,
            },
            to: DrawingPoint {
                column: 10,
                column_offset: 0,
                row: 11,
                row_offset: 0,
            },
        },
    );
    shape.geometry = Some("rect".into());
    shape.offset = (4876800, 1524000);
    shape.extent = (1219200, 571500);
    shape.fill = ShapeFill::Solid(ShapeColour::Rgb(0x336699));
    shape.text = Some(vec!["Q & A".into()]);
    shape
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn explicit_shape_text_runs_survive_save_and_reopen() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
    let mut shape = new_shape(20);
    shape.text = Some(vec!["A&B".into(), "C".into()]);
    shape.body.size = Some(1200); shape.body.bold = true;
    shape.body.colour = Some(ShapeColour::Rgb(0xff0000));
    shape.body.underline = true;
    shape.body.runs = vec![vec![
        ShapeTextRun { text: "A&".into(), face: None, size: 1200, bold: true, italic: false, underline: true, colour: Some(ShapeColour::Rgb(0xff0000)), look: Default::default() },
        ShapeTextRun { text: "B".into(), face: Some("A&B\"C".into()), size: 1000, bold: false, italic: true, underline: false, colour: None, look: Default::default() },
    ], vec![
        ShapeTextRun { text: "C".into(), face: None, size: 1000, bold: false, italic: true, underline: false, colour: None, look: Default::default() },
    ]];
    shapes.push(shape.clone());
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes }]);
    let (saved, _) = save_model(&loaded, &model);
    let loaded = load(&saved);
    let read = loaded.sheets()[0].shapes();
    let saved_shape = read.shapes.iter().find(|s| s.name == shape.name).unwrap();
    assert_eq!(saved_shape.text, shape.text);
    assert_eq!(saved_shape.body.runs, shape.body.runs);
    assert!(saved_shape.body.rich_runs_for(saved_shape.text.as_ref().unwrap()).is_some());
    let mut changed = saved_shape.clone();
    changed.body.bold = false;
    assert!(changed.body.rich_runs_for(changed.text.as_ref().unwrap()).is_none());
    changed = saved_shape.clone();
    changed.body.face = Some("Changed".into());
    assert!(changed.body.rich_runs_for(changed.text.as_ref().unwrap()).is_none());
}

/// What letters and paragraphs of a shape state is saved, also where the file has the shape already, and a new text there.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn looks_of_letters_and_paragraphs_survive_save_and_reopen() {
    use calc_doc::model::{ParagraphLook, RunLook, TextSpace};
    let look = RunLook {
        east_asian: Some("+mn-ea".into()), complex: Some("Tahoma".into()), symbol: Some("Wingdings".into()), underline: Some("dbl".into()), strike: Some("sngStrike".into()),
        caps: Some("small".into()), baseline: Some(-25_000), spacing: Some(-150), kerning: Some(1200),
    };
    let set = |shape: &mut Shape, runs: Vec<Vec<(&str, RunLook)>>| {
        let of = |(text, look): (&str, RunLook)| ShapeTextRun { text: text.into(), face: Some("+mn-lt".into()), look, ..shape.body.run_of("") };
        let runs: Vec<Vec<ShapeTextRun>> = runs.into_iter().map(|runs| runs.into_iter().map(of).collect()).collect();
        shape.text = Some(runs.iter().map(|runs| runs.iter().map(|run| run.text.as_str()).collect()).collect());
        shape.body.set_runs(runs);
    };
    let save = |loaded: &calc_doc::LoadedWorkbook, shape: &Shape| {
        let sheet = first_sheet(loaded);
        let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
        shapes.retain(|held| held.id != shape.id);
        shapes.push(shape.clone());
        let model = edited(loaded, vec![WorkbookOp::SetShapes { sheet, shapes }]);
        let again = load(&save_model(loaded, &model).0);
        let read = again.sheets()[0].shapes().shapes.iter().find(|held| held.name == shape.name).unwrap().clone();
        assert_eq!((&read.text, &read.body), (&shape.text, &shape.body));
        (again, read)
    };
    let mut shape = new_shape(22);
    shape.name = "Looks".into();
    set(&mut shape, vec![vec![("one ", RunLook::default()), ("two", look.clone())], vec![], vec![("three", RunLook::default())]]);
    (shape.body.size, shape.body.anchor) = (Some(1100), Some("t".into()));
    (shape.body.vertical_overflow, shape.body.horizontal_overflow) = (Some("clip".into()), Some("clip".into()));
    shape.body.alignment = vec![Some("ctr".into()), Some("l".into()), Some("r".into())];
    shape.body.paragraphs = vec![
        ParagraphLook { left: Some(12_700), first: Some(-6_350), within: Some(TextSpace::Lines(150_000)), after: Some(TextSpace::Points(600)), ..Default::default() },
        ParagraphLook::default(),
        ParagraphLook { level: Some(2), right: Some(25_400), on_line: Some("ctr".into()), right_to_left: Some(true), hanging: Some(false), ..Default::default() },
    ];
    let (loaded, mut shape) = save(&load(WORKBOOK), &shape);
    // Another part, with the same text.
    set(&mut shape, vec![vec![("on", look.clone()), ("e two", RunLook::default())], vec![], vec![("three", look.clone())]]);
    shape.body.paragraphs[0].after = None;
    shape.body.paragraphs[1].before = Some(TextSpace::Points(300));
    let (loaded, mut shape) = save(&loaded, &shape);
    // Another text.
    set(&mut shape, vec![vec![("new ", RunLook::default()), ("words", look)]]);
    shape.body.alignment.truncate(1);
    shape.body.paragraphs.truncate(1);
    let (loaded, mut shape) = save(&loaded, &shape);
    // One font for all.
    set(&mut shape, vec![vec![("new words", RunLook::default())]]);
    shape.body.paragraphs.clear();
    save(&loaded, &shape);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn explicit_single_shape_typeface_survives_save_and_reopen() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
    let mut shape = new_shape(21);
    shape.name = "Named font".into();
    shape.body.face = Some("A&B\"C".into());
    shape.body.underline = true;
    shapes.push(shape);
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes }]);
    let (saved, _) = save_model(&loaded, &model);
    let loaded = load(&saved);
    let read = loaded.sheets()[0].shapes();
    let saved_shape = read.shapes.iter().find(|s| s.name == "Named font").unwrap();
    assert_eq!(saved_shape.body.face.as_deref(), Some("A&B\"C"));
    assert!(saved_shape.body.underline);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_1__new_shapes_are_appended_and_stored_anchors_stay() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
    // id 2 is taken by the stored rectangle: the saver gives the next free id and the connector
    // glued to the new shape follows.
    let mut line = Shape::new(
        10,
        "Connector 10".into(),
        ShapeKind::Connector,
        ChartAnchor::TwoCell {
            from: DrawingPoint {
                column: 4,
                column_offset: 0,
                row: 9,
                row_offset: 0,
            },
            to: DrawingPoint {
                column: 8,
                column_offset: 0,
                row: 9,
                row_offset: 0,
            },
        },
    );
    line.geometry = Some("line".into());
    line.begin = Some(ShapeConnection { shape: 3, site: 3 });
    line.end = Some(ShapeConnection { shape: 2, site: 1 });
    shapes.push(new_shape(2));
    shapes.push(line);
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes }]);
    let (saved, _) = save_model(&loaded, &model);
    let before = part_text(WORKBOOK, "xl/drawings/drawing1.xml");
    let after = part_text(&saved, "xl/drawings/drawing1.xml");
    // Everything stored before the closing tag is still there, unchanged and first.
    let stored = before.trim_end().strip_suffix("</xdr:wsDr>").unwrap();
    assert!(
        after.starts_with(stored),
        "stored anchors are not rewritten"
    );
    assert!(after.contains("name=\"Rectangle 9\""));
    assert!(after.contains("Q &amp; A"));
    assert_eq!(
        part(&saved, "xl/media/image1.png"),
        part(WORKBOOK, "xl/media/image1.png")
    );

    let reloaded = load(&saved);
    let read = reloaded.sheets()[0].shapes();
    assert_eq!(read.unread, 1);
    assert_eq!(read.shapes.len(), 7);
    let new = &read.shapes[5];
    assert_eq!(
        (new.name.as_str(), new.kind, new.geometry.as_deref()),
        ("Rectangle 9", ShapeKind::Shape, Some("rect"))
    );
    assert_eq!(
        new.id, 11,
        "the colliding id 2 moved to the next free id (10 is the connector's)"
    );
    assert_eq!(new.fill, ShapeFill::Solid(ShapeColour::Rgb(0x336699)));
    assert_eq!(new.text.as_deref(), Some(&["Q & A".to_owned()][..]));
    assert_eq!(new.extent, (1219200, 571500));
    let glued = &read.shapes[6];
    assert_eq!(glued.begin, Some(ShapeConnection { shape: 3, site: 3 }));
    assert_eq!(glued.end, Some(ShapeConnection { shape: 11, site: 1 }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_1__editing_a_stored_object_refuses_at_save() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
    // A stored shape without a geometry is not written (its name, place, turn, text, fill and outline are, dc-zjsg.4).
    shapes[0].geometry = None;
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes: shapes.clone() }]);
    let plan = calc_doc::prepare_save(&loaded.snapshot(&model), &calc_doc::SavePolicy::default());
    let error = plan.err().expect("refused").to_string();
    assert!(error.contains("dc-zjsg.4"), "{error}");
    // One that a macro made another kind of is.
    shapes[0].geometry = Some("ellipse".into());
    shapes[0].adjust.clear();
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes: shapes.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().shapes[0], shapes[0]);
    // Renamed, it saves with the new name and everything else as stored.
    let mut shapes = loaded.model().definitions().shapes(sheet).to_vec();
    shapes[0].name = "Renamed".into();
    let model = edited(&loaded, vec![WorkbookOp::SetShapes { sheet, shapes: shapes.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().shapes[0], shapes[0]);
    // The loaded document itself still checks its own shape set.
    let own = loaded.model().definitions().shapes(sheet).to_vec();
    assert!(loaded.check_shape_set(sheet, &own).is_ok());
}

/// `bytes` with part `name` replaced by `content`, the other parts as they were.
fn with_part(bytes: &[u8], name: &str, content: &[u8]) -> Vec<u8> {
    use cdoc_m1_1_support::{build_zip, parse_zip, RawEntry};
    let archive = parse_zip(bytes);
    let entries: Vec<_> = archive
        .entries
        .iter()
        .map(|entry| {
            let payload = entry.payload(bytes);
            if entry.name == name {
                RawEntry::stored(&entry.name, content)
            } else if entry.method == 0 {
                RawEntry::stored(&entry.name, payload)
            } else {
                RawEntry::deflated(&entry.name, payload, entry.size, entry.crc32)
            }
        })
        .collect();
    build_zip(&entries)
}

/// dc-piw0 / dc-zjsg.1 corpus measure: Excel writes a shape that has an effect it added later as
/// `mc:AlternateContent` inside the anchor (a `Choice Requires="a14"` shape and a `Fallback`
/// without the effect). Excel reads the Choice, so the object is the Choice's shape; a Choice
/// requiring a namespace Excel does not know (here `zz9`) reads the Fallback; a Choice holding a
/// frame the model does not hold (a slicer) stays unread. The block is never rewritten: an
/// untouched save keeps the drawing part byte for byte.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_1__alternate_content_shapes_read_the_branch_excel_reads() {
    let original = String::from_utf8(part(WORKBOOK, "xl/drawings/drawing1.xml").unwrap()).unwrap();
    let start = original.find("<xdr:sp macro=\"\" textlink=\"\">").unwrap();
    let end = original[start..].find("</xdr:sp>").unwrap() + start + "</xdr:sp>".len();
    let sp = &original[start..end];
    let fallback = sp.replace("Rectangle 1", "Fallback 1");
    let wrap = |choice: &str, requires: &str| {
        format!(
            "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"{requires}\" xmlns:{requires}=\"urn:x\">{choice}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
        )
    };
    let name_of = |xml: String| {
        let bytes = with_part(WORKBOOK, "xl/drawings/drawing1.xml", xml.as_bytes());
        let loaded = load(&bytes);
        let read = loaded.sheets()[0].shapes();
        (
            read.shapes.first().map(|s| (s.id, s.name.clone())),
            read.unread,
            save_untouched(&bytes),
            bytes,
        )
    };
    let (first, unread, saved, bytes) = name_of(format!(
        "{}{}{}",
        &original[..start],
        wrap(sp, "a14"),
        &original[end..]
    ));
    assert_eq!(first, Some((2, "Rectangle 1".to_owned())));
    assert_eq!(unread, 1, "only the diagram frame stays unread");
    assert_eq!(
        part(&saved, "xl/drawings/drawing1.xml"),
        part(&bytes, "xl/drawings/drawing1.xml")
    );
    let (first, ..) = name_of(format!(
        "{}{}{}",
        &original[..start],
        wrap(sp, "zz9"),
        &original[end..]
    ));
    assert_eq!(first, Some((2, "Fallback 1".to_owned())));
    let frame = "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"9\" name=\"Slicer 1\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/drawing/2010/slicer\"/></a:graphic></xdr:graphicFrame>";
    let (first, unread, ..) = name_of(format!(
        "{}{}{}",
        &original[..start],
        wrap(frame, "sle15"),
        &original[end..]
    ));
    assert_eq!(first.map(|f| f.0), Some(3), "the next object, not the fallback");
    assert_eq!(unread, 2);
    // The block around the whole anchor (a form control or an a14 shape): the branch's anchor is read.
    let a_start = original.find("<xdr:twoCellAnchor>").unwrap();
    let a_end = original[a_start..].find("</xdr:twoCellAnchor>").unwrap() + a_start + "</xdr:twoCellAnchor>".len();
    let anchor = &original[a_start..a_end];
    let around = format!(
        "{}<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"a14\" xmlns:a14=\"urn:x\">{anchor}</mc:Choice></mc:AlternateContent>{}",
        &original[..a_start],
        &original[a_end..]
    );
    let (first, unread, saved, bytes) = name_of(around);
    assert_eq!(first, Some((2, "Rectangle 1".to_owned())));
    assert_eq!(unread, 1);
    assert_eq!(
        part(&saved, "xl/drawings/drawing1.xml"),
        part(&bytes, "xl/drawings/drawing1.xml")
    );
}

// dc-zjsg.2: the workbook the paint comparison draws (cargo xtask app paint-compare calc). Its shapes are
// added to shapes-base.xlsx by calc-doc's own save route; the committed shapes-paint.xlsx is that
// save. Regenerate with DNACALC_WRITE_FIXTURE=1 cargo test -p calc-doc --test calc-doc-integration drawing_layer::
// dc_zjsg_2__shapes_paint_workbook.
const SHAPES_BASE: &[u8] = include_bytes!("fixtures/drawing/shapes-base.xlsx");
const SHAPES_PAINT: &[u8] = include_bytes!("fixtures/drawing/shapes-paint.xlsx");

fn at(column: u32, row: u32) -> DrawingPoint {
    DrawingPoint { column, column_offset: 0, row, row_offset: 0 }
}

fn cells(from: DrawingPoint, to: DrawingPoint) -> ChartAnchor {
    ChartAnchor::TwoCell { from, to }
}

fn paint_shapes() -> Vec<Shape> {
    use calc_doc::model::ShapeLine;
    #[allow(non_snake_case)]
    use ShapeKind::{Connector, TextBox};
    const SHAPE: ShapeKind = ShapeKind::Shape;
    let rgb = |v| Some(ShapeColour::Rgb(v));
    let mut shapes = Vec::new();
    let mut add = |id: u32, name: &str, kind, geometry: &str, anchor, fill: ShapeFill, line: ShapeLine| -> usize {
        let mut shape = Shape::new(id, name.into(), kind, anchor);
        shape.geometry = Some(geometry.into());
        shape.extent = (952_500, 476_250);
        shape.fill = fill;
        shape.line = line;
        shapes.push(shape);
        shapes.len() - 1
    };
    let solid = |v| ShapeFill::Solid(ShapeColour::Rgb(v));
    let line = |weight: i64, colour: u32, dash: Option<&str>| ShapeLine {
        weight: Some(weight),
        hidden: false,
        colour: Some(ShapeColour::Rgb(colour)),
        dash: dash.map(str::to_owned),
        ..Default::default()
    };
    let hidden_line = ShapeLine { hidden: true, ..Default::default() };
    let a = add(2, "Rectangle 1", SHAPE, "rect", cells(at(1, 1), at(3, 4)), solid(0xFFC000), line(25_400, 0x1F4E79, None));
    let b = add(3, "Rounded 2", SHAPE, "roundRect", cells(at(4, 1), at(6, 4)), ShapeFill::None, line(38_100, 0xC00000, Some("dash")));
    let c = add(4, "Oval 3", SHAPE, "ellipse", cells(at(7, 1), at(9, 4)), solid(0x70AD47), hidden_line.clone());
    add(5, "Line 4", Connector, "line", cells(at(1, 6), at(3, 8)), ShapeFill::Style, line(19_050, 0xFF0000, Some("sysDash")));
    add(6, "Straight Connector 5", Connector, "straightConnector1", cells(at(4, 6), at(6, 6)), ShapeFill::Style, ShapeLine::default());
    let t = add(7, "TextBox 6", TextBox, "rect", cells(at(7, 6), at(9, 9)), solid(0xFFFF99), line(12_700, 0x7F7F7F, None));
    let u = add(8, "TextBox 7", TextBox, "rect", cells(at(1, 9), at(3, 11)), ShapeFill::None, hidden_line.clone());
    let v = add(9, "Rectangle 8", SHAPE, "rect", cells(at(2, 4), at(4, 7)), solid(0x5B9BD5), hidden_line.clone());
    let w = add(10, "Oval 9", SHAPE, "ellipse", ChartAnchor::OneCell { from: at(4, 9), width: 952_500, height: 476_250 }, solid(0xED7D31), hidden_line);
    let x = add(11, "Rectangle 10", SHAPE, "rect", ChartAnchor::Absolute { x: 5_715_000, y: 3_810_000, width: 1_143_000, height: 381_000 }, solid(0xA5A5A5), ShapeLine::default());
    shapes[3].flip_vertical = true;
    shapes[a].text = Some(vec!["Rectangle".into()]);
    shapes[a].body.anchor = Some("ctr".into());
    shapes[a].body.alignment = vec![Some("ctr".into())];
    shapes[a].body.colour = rgb(0x000000);
    shapes[b].text = Some(vec!["Dashed".into()]);
    shapes[b].body.colour = rgb(0xC00000);
    shapes[c].text = None;
    shapes[t].text = Some(vec!["Left aligned".into(), "Centre".into(), "Right aligned".into()]);
    shapes[t].body.left_inset = Some(182_880);
    shapes[t].body.top_inset = Some(182_880);
    shapes[t].body.right_inset = Some(182_880);
    shapes[t].body.bottom_inset = Some(182_880);
    shapes[t].body.anchor = Some("ctr".into());
    shapes[t].body.wrap = Some("square".into());
    shapes[t].body.alignment = vec![Some("l".into()), Some("ctr".into()), Some("r".into())];
    shapes[t].body.size = Some(1400);
    shapes[t].body.bold = true;
    shapes[t].body.colour = rgb(0x1F4E79);
    shapes[u].text = Some(vec!["Bottom, no wrap, a long line past the right edge".into()]);
    shapes[u].body.anchor = Some("b".into());
    shapes[u].body.wrap = Some("none".into());
    shapes[v].text = Some(vec!["Over hidden D and row 6".into()]);
    shapes[v].body.colour = rgb(0xFFFFFF);
    shapes[w].text = None;
    shapes[x].text = Some(vec!["Absolute".into()]);
    shapes[x].body.anchor = Some("ctr".into());
    shapes[x].body.alignment = vec![Some("ctr".into())];
    shapes[x].body.colour = rgb(0x000000);
    shapes
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_2__shapes_paint_workbook() {
    let base = load(SHAPES_BASE);
    let sheet = first_sheet(&base);
    let model = edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes: paint_shapes() }]);
    let (saved, _) = save_model(&base, &model);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("DNACALC_WRITE_FIXTURE").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drawing/shapes-paint.xlsx"),
            &saved,
        )
        .unwrap();
    }
    // Lines that stand together in the middle of the shape stay so.
    let mut centred = paint_shapes();
    let held = centred.iter_mut().filter(|shape| shape.text.is_some()).map(|shape| shape.body.anchor_centre = true).count();
    let (kept, _) = save_model(&base, &edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes: centred }]));
    let kept = load(&kept);
    assert!(held > 0);
    assert_eq!(kept.sheets()[0].shapes().shapes.iter().filter(|shape| shape.body.anchor_centre).count(), held);
    // The committed workbook is that save: it reads back as the shapes made, with their text bodies.
    let committed = load(SHAPES_PAINT);
    let read = committed.sheets()[0].shapes();
    assert_eq!(read.unread, 0);
    let made = paint_shapes();
    assert_eq!(read.shapes.len(), made.len());
    for (read, made) in read.shapes.iter().zip(&made) {
        assert_eq!(read.name, made.name);
        assert_eq!(read.kind, made.kind);
        assert_eq!(read.geometry, made.geometry, "{}", made.name);
        assert_eq!(read.anchor, made.anchor, "{}", made.name);
        assert_eq!(read.fill, made.fill, "{}", made.name);
        assert_eq!(read.line.weight, made.line.weight, "{}", made.name);
        assert_eq!(read.line.dash, made.line.dash, "{}", made.name);
        assert_eq!(read.flip_vertical, made.flip_vertical, "{}", made.name);
        // A shape without text is saved with one empty paragraph, as Excel writes it.
        let blank = || (made.kind != ShapeKind::Connector).then(|| vec![String::new()]);
        assert_eq!(read.text, made.text.clone().or_else(blank), "{}", made.name);
        assert_eq!(read.body.anchor.as_deref().unwrap_or("t"), made.body.anchor.as_deref().unwrap_or("t"), "{}", made.name);
        assert_eq!(read.body.wrap, made.body.wrap, "{}", made.name);
        assert_eq!(read.body.left_inset, made.body.left_inset, "{}", made.name);
        assert_eq!(read.body.size.unwrap_or(1100), made.body.size.unwrap_or(1100), "{}", made.name);
        assert_eq!((read.body.bold, &read.body.colour), (made.body.bold, &made.body.colour), "{}", made.name);
        let aligned: Vec<_> = read.body.alignment.iter().map(|a| a.as_deref()).collect();
        let stated: Vec<_> = made.body.alignment.iter().map(|a| a.as_deref()).collect();
        if !stated.is_empty() {
            assert_eq!(aligned, stated, "{}", made.name);
        }
    }
}

// dc-zjsg.2 second slice: rotation and flips, arrowheads, gradients, groups and the presets beyond the
// first five, on the same base workbook. The shapes sit below row 12 on the default 64 by 20 pixel cells,
// in slots 256 px wide (`slot`); a turned shape is anchored by the box around it, as Excel
// anchors it. Regenerate with DNACALC_WRITE_FIXTURE=1 cargo test -p calc-doc --test calc-doc-integration drawing_layer::
// dc_zjsg_2__shapes_paint2_workbook.
const SHAPES_PAINT2: &[u8] = include_bytes!("fixtures/drawing/shapes-paint2.xlsx");
const CELL_W: i64 = 609_600;
const CELL_H: i64 = 190_500;

/// The anchor of a box of `w` by `h` EMU centred in slot `column` (4 cells wide) at `row` cells down, in the grid below row 12.
fn slot(column: i64, row: i64, w: i64, h: i64) -> ChartAnchor {
    let (cx, cy) = (column * 4 * CELL_W + 2 * CELL_W, row * CELL_H);
    let corner = |x: i64, y: i64| DrawingPoint {
        column: 5 + (x / CELL_W) as u32,
        column_offset: x % CELL_W,
        row: 12 + (y / CELL_H) as u32,
        row_offset: y % CELL_H,
    };
    ChartAnchor::TwoCell { from: corner(cx - w / 2, cy - h / 2), to: corner(cx + w / 2, cy + h / 2) }
}

/// The box around a `w` by `h` shape turned by `degrees`.
fn around(w: i64, h: i64, degrees: f64) -> (i64, i64) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (
        (w as f64 * cos.abs() + h as f64 * sin.abs()).round() as i64,
        (w as f64 * sin.abs() + h as f64 * cos.abs()).round() as i64,
    )
}

/// A shape of `size` in slot `(column, row)`, turned by `degrees`, filled and outlined blue, its name as its text.
fn put(
    shapes: &mut Vec<Shape>,
    next: &mut u32,
    name: &str,
    kind: ShapeKind,
    prst: &str,
    (column, row): (i64, i64),
    size: (i64, i64),
    degrees: f64,
) -> usize {
    let (bw, bh) = around(size.0, size.1, degrees);
    let mut shape = Shape::new(*next, name.into(), kind, slot(column, row, bw, bh));
    *next += 1;
    shape.geometry = Some(prst.into());
    shape.extent = size;
    shape.rotation = (degrees * 60_000.0) as i64;
    shape.fill = ShapeFill::Solid(ShapeColour::Rgb(0x2E75B6));
    shape.line = calc_doc::model::ShapeLine { weight: Some(19_050), colour: Some(ShapeColour::Rgb(0x1F3864)), ..Default::default() };
    shape.text = Some(vec![name.into()]);
    shape.body.anchor = Some("ctr".into());
    shape.body.alignment = vec![Some("ctr".into())];
    shape.body.size = Some(900);
    shape.body.colour = Some(ShapeColour::Rgb(0xFFFFFF));
    shapes.push(shape);
    shapes.len() - 1
}

fn paint2_shapes() -> Vec<Shape> {
    use calc_doc::model::{LineEnd, ShapeGradient, ShapeLine};
    const W: i64 = 3 * CELL_W;
    const H: i64 = 3 * CELL_H;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut next = 2u32;
    // Turns and flips.
    let mut rotated = Vec::new();
    rotated.push(put(&mut shapes, &mut next, "Rot 30 rect", ShapeKind::Shape, "rect", (0, 6), (W, H), 30.0));
    rotated.push(put(&mut shapes, &mut next, "Rot 90 roundRect", ShapeKind::Shape, "roundRect", (1, 6), (W, H), 90.0));
    rotated.push(put(&mut shapes, &mut next, "Rot 45 flipH parallelogram", ShapeKind::Shape, "parallelogram", (2, 6), (W, H), 45.0));
    rotated.push(put(&mut shapes, &mut next, "Rot 180 rightArrow", ShapeKind::Shape, "rightArrow", (3, 6), (W, H), 180.0));
    let flip_h = put(&mut shapes, &mut next, "FlipH rightArrow", ShapeKind::Shape, "rightArrow", (0, 16), (W, H), 0.0);
    shapes[flip_h].flip_horizontal = true;
    let flip_v = put(&mut shapes, &mut next, "FlipV triangle text", ShapeKind::Shape, "triangle", (1, 16), (W, H), 0.0);
    shapes[flip_v].flip_vertical = true;
    let both = put(&mut shapes, &mut next, "FlipH+V rtTriangle", ShapeKind::Shape, "rtTriangle", (2, 16), (W, H), 0.0);
    shapes[both].flip_horizontal = true;
    shapes[both].flip_vertical = true;
    let tb = put(&mut shapes, &mut next, "TextBox rot 20", ShapeKind::TextBox, "rect", (3, 16), (W, H), 20.0);
    shapes[tb].fill = ShapeFill::Solid(ShapeColour::Rgb(0xFFFF99));
    shapes[tb].body.colour = Some(ShapeColour::Rgb(0x000000));
    // Arrowheads, a thin and a thick line of each type, head and tail, sizes.
    let end = |kind: &str, w: &str, len: &str| Some(LineEnd { kind: kind.into(), width: Some(w.into()), length: Some(len.into()) });
    let arrows: [(&str, Option<LineEnd>, Option<LineEnd>, i64); 12] = [
        ("Arrow triangle med 1pt", None, end("triangle", "med", "med"), 12_700),
        ("Arrow stealth med 1pt", None, end("stealth", "med", "med"), 12_700),
        ("Arrow diamond med 1pt", None, end("diamond", "med", "med"), 12_700),
        ("Arrow oval med 1pt", None, end("oval", "med", "med"), 12_700),
        ("Arrow open med 1pt", None, end("arrow", "med", "med"), 12_700),
        ("Arrow both triangle lg 1pt", end("triangle", "lg", "lg"), end("triangle", "lg", "lg"), 12_700),
        ("Arrow triangle sm 1pt", None, end("triangle", "sm", "sm"), 12_700),
        ("Arrow triangle med 4.5pt", None, end("triangle", "med", "med"), 57_150),
        ("Arrow stealth lg 4.5pt", None, end("stealth", "lg", "lg"), 57_150),
        ("Arrow oval wide short 3pt", end("oval", "lg", "sm"), None, 38_100),
        ("Arrow head diamond 3pt", end("diamond", "med", "med"), None, 38_100),
        ("Arrow open lg 3pt", None, end("arrow", "lg", "lg"), 38_100),
    ];
    for (i, (name, head, tail, weight)) in arrows.into_iter().enumerate() {
        let (column, row) = (i as i64 % 4, 24 + 4 * (i as i64 / 4));
        let kind = if i % 2 == 0 { ShapeKind::Connector } else { ShapeKind::Connector };
        let index = put(&mut shapes, &mut next, name, kind, if i % 2 == 0 { "straightConnector1" } else { "line" }, (column, row), (W, H), 0.0);
        let line = &mut shapes[index];
        line.text = None;
        line.fill = ShapeFill::Style;
        line.line = ShapeLine { weight: Some(weight), colour: Some(ShapeColour::Rgb(0xC00000)), head, tail, ..Default::default() };
        // Some lines run up, some down.
        line.flip_vertical = i % 3 == 1;
    }
    // Gradients.
    let stops = vec![(0, ShapeColour::Rgb(0xFF0000)), (50_000, ShapeColour::Rgb(0xFFFF00)), (100_000, ShapeColour::Rgb(0x0070C0))];
    let linear = |angle: i64, scaled: bool| ShapeFill::Gradient(ShapeGradient { stops: stops.clone(), angle: Some(angle), scaled, path: None, focus: None });
    let path = |kind: &str, focus: [i64; 4]| ShapeFill::Gradient(ShapeGradient { stops: stops.clone(), angle: None, scaled: false, path: Some(kind.into()), focus: Some(focus) });
    let gradients = [
        ("Grad linear 0", linear(0, false)),
        ("Grad linear 90", linear(5_400_000, false)),
        ("Grad linear 45 scaled", linear(2_700_000, true)),
        ("Grad linear 45 unscaled", linear(2_700_000, false)),
        ("Grad path circle centre", path("circle", [50_000, 50_000, 50_000, 50_000])),
        ("Grad path rect top-left", path("rect", [0, 0, 100_000, 100_000])),
        ("Grad path shape", path("shape", [50_000, 50_000, 50_000, 50_000])),
        ("Grad linear 315 ellipse", linear(18_900_000, false)),
    ];
    for (i, (name, fill)) in gradients.into_iter().enumerate() {
        let index = put(&mut shapes, &mut next, name, ShapeKind::Shape, if i == 7 { "ellipse" } else { "rect" }, (i as i64 % 4, 38 + 4 * (i as i64 / 4)), (W, H), 0.0);
        shapes[index].fill = fill;
    }
    // Groups of a rectangle and an ellipse in a child space of their own.
    for (i, (name, flip_h, degrees)) in [("Group plain", false, 0.0), ("Group flipH", true, 0.0), ("Group rot 20", false, 20.0)].into_iter().enumerate() {
        let index = put(&mut shapes, &mut next, name, ShapeKind::Group, "rect", (i as i64, 48), (W, H), degrees);
        let group = &mut shapes[index];
        group.geometry = None;
        group.text = None;
        group.fill = ShapeFill::Style;
        group.line = ShapeLine::default();
        group.flip_horizontal = flip_h;
        group.child_offset = (100_000, 100_000);
        group.child_extent = (2_000_000, 1_000_000);
        let mut square = Shape::new(next + 100, format!("{name} rect"), ShapeKind::Shape, group.anchor);
        square.geometry = Some("rect".into());
        square.offset = (100_000, 100_000);
        square.extent = (1_000_000, 1_000_000);
        square.fill = ShapeFill::Solid(ShapeColour::Rgb(0x70AD47));
        square.rotation = 0;
        let mut oval = Shape::new(next + 101, format!("{name} oval"), ShapeKind::Shape, group.anchor);
        oval.geometry = Some("ellipse".into());
        oval.offset = (1_100_000, 300_000);
        oval.extent = (900_000, 600_000);
        oval.fill = ShapeFill::Solid(ShapeColour::Rgb(0xED7D31));
        oval.text = Some(vec!["oval".into()]);
        oval.body.anchor = Some("ctr".into());
        oval.body.colour = Some(ShapeColour::Rgb(0x000000));
        let mut arrow = Shape::new(next + 102, format!("{name} arrow"), ShapeKind::Shape, group.anchor);
        arrow.geometry = Some("rightArrow".into());
        arrow.offset = (100_000, 1_000_000);
        arrow.extent = (800_000, 100_000);
        arrow.fill = ShapeFill::Solid(ShapeColour::Rgb(0x7030A0));
        arrow.rotation = 1_800_000;
        group.children = vec![square, oval, arrow];
        next += 3;
    }
    // The presets, default adjusts and some others.
    let presets: [(&str, &[(&str, i64)]); 28] = [
        ("triangle", &[]),
        ("triangle", &[("adj", 20_000)]),
        ("rtTriangle", &[]),
        ("diamond", &[]),
        ("parallelogram", &[]),
        ("parallelogram", &[("adj", 60_000)]),
        ("trapezoid", &[]),
        ("trapezoid", &[("adj", 40_000)]),
        ("pentagon", &[]),
        ("hexagon", &[]),
        ("hexagon", &[("adj", 40_000), ("vf", 115_470)]),
        ("octagon", &[]),
        ("rightArrow", &[]),
        ("rightArrow", &[("adj1", 25_000), ("adj2", 80_000)]),
        ("leftArrow", &[]),
        ("upArrow", &[]),
        ("downArrow", &[]),
        ("chevron", &[]),
        ("chevron", &[("adj", 80_000)]),
        ("wedgeRectCallout", &[]),
        ("wedgeRectCallout", &[("adj1", 70_000), ("adj2", -30_000)]),
        ("wedgeRoundRectCallout", &[]),
        ("wedgeRoundRectCallout", &[("adj1", -45_000), ("adj2", -70_000), ("adj3", 30_000)]),
        ("roundRect", &[("adj", 50_000)]),
        ("flowChartProcess", &[]),
        ("flowChartDecision", &[]),
        ("flowChartTerminator", &[]),
        ("flowChartDocument", &[]),
    ];
    for (i, (prst, adjust)) in presets.into_iter().enumerate() {
        let label = if adjust.is_empty() { prst.to_owned() } else { format!("{prst} {}", adjust.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(",")) };
        let index = put(&mut shapes, &mut next, &label, ShapeKind::Shape, prst, (i as i64 % 4, 56 + 4 * (i as i64 / 4)), (W, H), 0.0);
        shapes[index].adjust = adjust.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
    }
    shapes
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_2__shapes_paint2_workbook() {
    let base = load(SHAPES_BASE);
    let sheet = first_sheet(&base);
    let model = edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes: paint2_shapes() }]);
    let (saved, _) = save_model(&base, &model);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("DNACALC_WRITE_FIXTURE").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drawing/shapes-paint2.xlsx"), &saved).unwrap();
    }
    // The committed workbook is that save and reads back as the objects made.
    let committed = load(SHAPES_PAINT2);
    let read = committed.sheets()[0].shapes();
    assert_eq!(read.unread, 0);
    let made = paint2_shapes();
    assert_eq!(read.shapes.len(), made.len());
    fn same(read: &Shape, made: &Shape) {
        assert_eq!(read.name, made.name);
        assert_eq!(read.kind, made.kind, "{}", made.name);
        assert_eq!(read.geometry, made.geometry, "{}", made.name);
        assert_eq!((read.offset, read.extent), (made.offset, made.extent), "{}", made.name);
        assert_eq!(read.rotation, made.rotation, "{}", made.name);
        assert_eq!((read.flip_horizontal, read.flip_vertical), (made.flip_horizontal, made.flip_vertical), "{}", made.name);
        assert_eq!(read.adjust, made.adjust, "{}", made.name);
        assert_eq!((read.child_offset, read.child_extent), (made.child_offset, made.child_extent), "{}", made.name);
        assert_eq!(read.fill, made.fill, "{}", made.name);
        assert_eq!((read.line.head.clone(), read.line.tail.clone()), (made.line.head.clone(), made.line.tail.clone()), "{}", made.name);
        assert_eq!(read.line.weight, made.line.weight, "{}", made.name);
        assert_eq!(read.children.len(), made.children.len(), "{}", made.name);
        for (r, m) in read.children.iter().zip(&made.children) {
            same(r, m);
        }
    }
    for (read, made) in read.shapes.iter().zip(&made) {
        same(read, made);
        assert_eq!(read.anchor, made.anchor, "{}", made.name);
    }
}

// dc-zjsg.3: the workbook the picture paint comparison draws, on the same base. Its pictures are the test card of
// fixtures/drawing/pictures (make-pictures.py) in each format, added by calc-doc's save route. Regenerate with
// DNACALC_WRITE_FIXTURE=1 cargo test -p calc-doc --test calc-doc-integration drawing_layer::dc_zjsg_3__pictures_paint_workbook.
const PICTURES_PAINT: &[u8] = include_bytes!("fixtures/drawing/pictures-paint.xlsx");
const CARD_PNG: &[u8] = include_bytes!("fixtures/drawing/pictures/card.png");
const CARD_JPG: &[u8] = include_bytes!("fixtures/drawing/pictures/card.jpg");
const CARD_GIF: &[u8] = include_bytes!("fixtures/drawing/pictures/card.gif");
const CARD_BMP: &[u8] = include_bytes!("fixtures/drawing/pictures/card.bmp");
const CARD_SVG: &[u8] = include_bytes!("fixtures/drawing/pictures/card.svg");
const BARE_EMF: &[u8] = include_bytes!("fixtures/drawing/pictures/bare.emf");
const PNG_EMF: &[u8] = include_bytes!("fixtures/drawing/pictures/withpng.emf");
const BARE_WMF: &[u8] = include_bytes!("fixtures/drawing/pictures/bare.wmf");

fn zip_names(package: &[u8]) -> Vec<String> {
    cdoc_m1_1_support::parse_zip(package).entries.iter().map(|e| e.name.clone()).collect()
}

fn media(content_type: &str, bytes: &[u8]) -> calc_doc::model::PictureMedia {
    calc_doc::model::PictureMedia {
        part: String::new(),
        content_type: content_type.into(),
        size: bytes.len() as u64,
        bytes: bytes.into(),
    }
}

fn pictures() -> Vec<Shape> {
    use calc_doc::model::{ShapeLine, ShapePicture};
    // The card is 160 by 100: 1828800 by 1143000 EMU (192 by 120 px).
    const W: i64 = 1_828_800;
    const H: i64 = 1_143_000;
    let list: [(&str, calc_doc::model::PictureMedia, Option<calc_doc::model::PictureMedia>, [i64; 4], f64, bool); 11] = [
        ("Pic PNG", media("image/png", CARD_PNG), None, [0; 4], 0.0, false),
        ("Pic JPEG", media("image/jpeg", CARD_JPG), None, [0; 4], 0.0, false),
        ("Pic GIF", media("image/gif", CARD_GIF), None, [0; 4], 0.0, false),
        ("Pic BMP", media("image/bmp", CARD_BMP), None, [0; 4], 0.0, false),
        // Cropped by 25% left and right, 10% top and 40% bottom: the red/green boundary and the arrow's middle remain.
        ("Pic PNG crop", media("image/png", CARD_PNG), None, [25_000, 10_000, 25_000, 40_000], 0.0, false),
        ("Pic PNG rot 30 outlined", media("image/png", CARD_PNG), None, [0; 4], 30.0, true),
        ("Pic SVG with PNG fallback", media("image/png", CARD_PNG), Some(media("image/svg+xml", CARD_SVG)), [0; 4], 0.0, false),
        ("Pic EMF bare", media("image/x-emf", BARE_EMF), None, [0; 4], 0.0, false),
        ("Pic EMF with PNG", media("image/x-emf", PNG_EMF), None, [0; 4], 0.0, false),
        ("Pic WMF bare", media("image/x-wmf", BARE_WMF), None, [0; 4], 0.0, false),
        ("Pic PNG rot 90 crop", media("image/png", CARD_PNG), None, [0, 0, 50_000, 0], 90.0, false),
    ];
    let mut shapes = Vec::new();
    for (i, (name, image, svg, crop, degrees, outlined)) in list.into_iter().enumerate() {
        let (bw, bh) = around(W, H, degrees);
        let mut shape = Shape::new(2 + i as u32, name.into(), ShapeKind::Picture, slot(i as i64 % 4, 6 + 10 * (i as i64 / 4), bw, bh));
        shape.geometry = Some("rect".into());
        shape.extent = (W, H);
        shape.rotation = (degrees * 60_000.0) as i64;
        if outlined {
            shape.line = ShapeLine { weight: Some(38_100), colour: Some(ShapeColour::Rgb(0xC00000)), dash: Some("dash".into()), ..Default::default() };
        }
        shape.description = Some(format!("{name} (test card)"));
        shape.media = Some(ShapePicture { image: Some(image), svg, crop, link: None });
        shapes.push(shape);
    }
    shapes
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_3__pictures_paint_workbook() {
    let base = load(SHAPES_BASE);
    let sheet = first_sheet(&base);
    let model = edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes: pictures() }]);
    let (saved, _) = save_model(&base, &model);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("DNACALC_WRITE_FIXTURE").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drawing/pictures-paint.xlsx"), &saved).unwrap();
    }
    // The save wrote an image part per picture (the SVG's too) and the drawing relates them.
    let names = zip_names(&saved);
    let media_parts: Vec<_> = names.iter().filter(|n| n.starts_with("xl/media/")).collect();
    assert_eq!(media_parts.len(), 12, "{names:?}");
    assert_eq!(media_parts.iter().filter(|n| n.ends_with(".svg")).count(), 1, "{media_parts:?}");
    // The committed workbook is that save: it reads back with each picture's bytes, crop and description.
    let committed = load(PICTURES_PAINT);
    let read = committed.sheets()[0].shapes();
    assert_eq!(read.unread, 0);
    let made = pictures();
    assert_eq!(read.shapes.len(), made.len());
    for (read, made) in read.shapes.iter().zip(&made) {
        assert_eq!((read.name.as_str(), read.kind), (made.name.as_str(), ShapeKind::Picture));
        assert_eq!(read.anchor, made.anchor, "{}", made.name);
        assert_eq!((read.rotation, read.extent), (made.rotation, made.extent), "{}", made.name);
        assert_eq!(read.line.weight, made.line.weight, "{}", made.name);
        let (r, m) = (read.media.as_ref().unwrap(), made.media.as_ref().unwrap());
        assert_eq!(r.crop, m.crop, "{}", made.name);
        assert_eq!(read.description, made.description, "{}", made.name);
        assert_eq!(&r.image.as_ref().unwrap().bytes, &m.image.as_ref().unwrap().bytes, "{}", made.name);
        assert_eq!(r.image.as_ref().unwrap().content_type, m.image.as_ref().unwrap().content_type, "{}", made.name);
        assert_eq!(r.svg.as_ref().map(|s| (&s.bytes, s.content_type.as_str())), m.svg.as_ref().map(|s| (&s.bytes, s.content_type.as_str())), "{}", made.name);
    }
}

// dc-zjsg.2 / dc-zjsg.3, third slice: the workbook the third paint comparison draws, on the same base: colour
// modifiers, outer shadows, the text rectangles of presets, bent and curved connectors with adjusts, flipped
// pictures and pictures inside groups, in slots 256 px wide below row 12 (`slot`). Regenerate with
// DNACALC_WRITE_FIXTURE=1 cargo test -p calc-doc --test calc-doc-integration drawing_layer::dc_zjsg_2__shapes_paint3_workbook.
const SHAPES_PAINT3: &[u8] = include_bytes!("fixtures/drawing/shapes-paint3.xlsx");

fn modified(base: ShapeColour, modifiers: &[(&str, i64)]) -> ShapeColour {
    ShapeColour::Modified(Box::new(base), modifiers.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect())
}

fn paint3_shapes() -> Vec<Shape> {
    use calc_doc::model::{LineEnd, ShapeLine, ShapePicture, ShapeShadow};
    const W: i64 = 3 * CELL_W;
    const H: i64 = 3 * CELL_H;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut next = 2u32;
    let scheme = |name: &str| ShapeColour::Scheme(name.into());
    // Colour modifiers: Excel's palette variants of accent 1 and 2, then the others.
    let swatches: [(&str, ShapeColour); 12] = [
        ("Mod accent1 lumMod60 lumOff40", modified(scheme("accent1"), &[("lumMod", 60_000), ("lumOff", 40_000)])),
        ("Mod accent1 lumMod75", modified(scheme("accent1"), &[("lumMod", 75_000)])),
        ("Mod accent2 lumMod20 lumOff80", modified(scheme("accent2"), &[("lumMod", 20_000), ("lumOff", 80_000)])),
        ("Mod accent1 shade50", modified(scheme("accent1"), &[("shade", 50_000)])),
        ("Mod accent1 tint40", modified(scheme("accent1"), &[("tint", 40_000)])),
        ("Mod accent5 satMod50", modified(scheme("accent5"), &[("satMod", 50_000)])),
        ("Mod srgb red alpha50", modified(ShapeColour::Rgb(0xFF0000), &[("alpha", 50_000)])),
        ("Mod accent4 lumMod50", modified(scheme("accent4"), &[("lumMod", 50_000)])),
        ("Mod srgb 70AD47 lumOff-20", modified(ShapeColour::Rgb(0x70AD47), &[("lumOff", -20_000)])),
        ("Mod tx2 lumMod 90 lumOff 10", modified(scheme("tx2"), &[("lumMod", 90_000), ("lumOff", 10_000)])),
        ("Mod bg1 lumMod 85", modified(scheme("bg1"), &[("lumMod", 85_000)])),
        ("Mod accent6 hueOff 60", modified(scheme("accent6"), &[("hueOff", 3_600_000)])),
    ];
    for (i, (name, colour)) in swatches.into_iter().enumerate() {
        let index = put(&mut shapes, &mut next, name, ShapeKind::Shape, "rect", (i as i64 % 4, 6 + 4 * (i as i64 / 4)), (W, H), 0.0);
        shapes[index].fill = ShapeFill::Solid(colour);
        shapes[index].line = ShapeLine { weight: Some(28_575), colour: Some(modified(scheme("accent3"), &[("alpha", 60_000)])), ..Default::default() };
        shapes[index].body.colour = Some(ShapeColour::Rgb(0x000000));
    }
    // Outer shadows (rows 20 to 31): Excel's offset-bottom-right look, a wide blur, a scaled one aligned to the
    // top, a shadow of an outline only, of a turned shape both ways, of a line, and of a gradient-free ellipse.
    let shadow = |blur: i64, distance: i64, degrees: i64, alpha: i64, algn: Option<&str>, scale: (i64, i64), rotate: bool| ShapeShadow {
        blur,
        distance,
        direction: degrees * 60_000,
        scale,
        align: algn.map(str::to_owned),
        rotate_with_shape: rotate,
        colour: modified(ShapeColour::Rgb(0), &[("alpha", alpha)]),
    };
    let cases: [(&str, &str, f64, ShapeShadow); 8] = [
        ("Shadow offset BR blur 4pt", "rect", 0.0, shadow(50_800, 38_100, 45, 40_000, Some("tl"), (100_000, 100_000), false)),
        ("Shadow wide blur 12pt dist 8pt", "roundRect", 0.0, shadow(152_400, 101_600, 90, 50_000, None, (100_000, 100_000), false)),
        ("Shadow no blur dir 0", "rect", 0.0, shadow(0, 76_200, 0, 60_000, Some("l"), (100_000, 100_000), false)),
        ("Shadow scaled 90% algn t", "ellipse", 0.0, shadow(63_500, 0, 0, 35_000, Some("t"), (90_000, 90_000), false)),
        ("Shadow rot 30 not with shape", "rect", 30.0, shadow(50_800, 76_200, 45, 50_000, Some("tl"), (100_000, 100_000), false)),
        ("Shadow rot 30 with shape", "rect", 30.0, shadow(50_800, 76_200, 45, 50_000, Some("tl"), (100_000, 100_000), true)),
        ("Shadow diamond", "diamond", 0.0, shadow(38_100, 50_800, 135, 45_000, Some("b"), (100_000, 100_000), false)),
        ("Shadow flowChartDocument", "flowChartDocument", 0.0, shadow(50_800, 63_500, 60, 45_000, Some("br"), (100_000, 100_000), false)),
    ];
    for (i, (name, prst, degrees, s)) in cases.into_iter().enumerate() {
        let index = put(&mut shapes, &mut next, name, ShapeKind::Shape, prst, (i as i64 % 4, 22 + 5 * (i as i64 / 4)), (W, H), degrees);
        shapes[index].shadow = Some(s);
    }
    let outline = put(&mut shapes, &mut next, "Shadow of an outline only", ShapeKind::Shape, "rect", (0, 32), (W, H), 0.0);
    shapes[outline].fill = ShapeFill::None;
    shapes[outline].body.colour = Some(ShapeColour::Rgb(0x000000));
    shapes[outline].shadow = Some(shadow(50_800, 63_500, 45, 50_000, Some("tl"), (100_000, 100_000), false));
    let line = put(&mut shapes, &mut next, "Shadow of a line", ShapeKind::Connector, "line", (1, 32), (W, H), 0.0);
    shapes[line].shadow = Some(shadow(25_400, 63_500, 90, 50_000, Some("tl"), (100_000, 100_000), false));
    shapes[line].line.weight = Some(38_100);
    // The text rectangles of presets: a long text in each, wrapping inside the preset's rectangle (rows 38 on).
    let presets: [(&str, &[(&str, i64)]); 20] = [
        ("roundRect", &[("adj", 50_000)]),
        ("ellipse", &[]),
        ("triangle", &[]),
        ("rtTriangle", &[]),
        ("diamond", &[]),
        ("flowChartDecision", &[]),
        ("octagon", &[]),
        ("trapezoid", &[]),
        ("parallelogram", &[]),
        ("hexagon", &[]),
        ("pentagon", &[]),
        ("rightArrow", &[]),
        ("leftArrow", &[]),
        ("upArrow", &[]),
        ("downArrow", &[]),
        ("chevron", &[]),
        ("flowChartTerminator", &[]),
        ("flowChartDocument", &[]),
        ("wedgeRectCallout", &[]),
        ("wedgeRoundRectCallout", &[("adj1", -20_833), ("adj2", 62_500), ("adj3", 40_000)]),
    ];
    for (i, (prst, adjust)) in presets.into_iter().enumerate() {
        let name = format!("TextRect {prst}");
        let index = put(&mut shapes, &mut next, &name, ShapeKind::Shape, prst, (i as i64 % 4, 38 + 5 * (i as i64 / 4)), (W, H), 0.0);
        shapes[index].adjust = adjust.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
        shapes[index].fill = ShapeFill::Solid(modified(scheme("accent1"), &[("lumMod", 40_000), ("lumOff", 60_000)]));
        shapes[index].body.colour = Some(ShapeColour::Rgb(0x000000));
        shapes[index].text = Some(vec![format!("{name} text wraps inside the text rectangle of its preset geometry")]);
    }
    // Bent and curved connectors with adjusts, arrowheads at the ends, some flipped and turned (rows 66 on).
    let connectors: [(&str, &[(&str, i64)], bool, bool, f64); 16] = [
        ("bentConnector2", &[], false, false, 0.0),
        ("bentConnector3", &[], false, false, 0.0),
        ("bentConnector3", &[("adj1", 25_000)], false, false, 0.0),
        ("bentConnector4", &[("adj1", 30_000), ("adj2", 120_000)], false, false, 0.0),
        ("bentConnector5", &[("adj1", 20_000), ("adj2", 40_000), ("adj3", 80_000)], false, false, 0.0),
        ("bentConnector3", &[], true, false, 0.0),
        ("bentConnector3", &[], false, true, 0.0),
        ("bentConnector2", &[], true, true, 0.0),
        ("curvedConnector2", &[], false, false, 0.0),
        ("curvedConnector3", &[], false, false, 0.0),
        ("curvedConnector3", &[("adj1", 25_000)], false, false, 0.0),
        ("curvedConnector4", &[("adj1", 30_000), ("adj2", 120_000)], false, false, 0.0),
        ("curvedConnector5", &[("adj1", 20_000), ("adj2", 40_000), ("adj3", 80_000)], false, false, 0.0),
        ("curvedConnector3", &[], true, false, 0.0),
        ("bentConnector3", &[], false, false, 90.0),
        ("curvedConnector3", &[], false, true, 90.0),
    ];
    for (i, (prst, adjust, flip_h, flip_v, degrees)) in connectors.into_iter().enumerate() {
        let tag = format!("{}{}{}{}", if flip_h { " flipH" } else { "" }, if flip_v { " flipV" } else { "" }, if degrees != 0.0 { " rot 90" } else { "" }, if adjust.is_empty() { String::new() } else { format!(" {}", adjust.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(",")) });
        let name = format!("Conn {prst}{tag}");
        let index = put(&mut shapes, &mut next, &name, ShapeKind::Connector, prst, (i as i64 % 4, 66 + 5 * (i as i64 / 4)), (W, H), degrees);
        let s = &mut shapes[index];
        s.adjust = adjust.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
        s.flip_horizontal = flip_h;
        s.flip_vertical = flip_v;
        s.fill = ShapeFill::None;
        s.text = None;
        s.line = ShapeLine {
            weight: Some(25_400),
            colour: Some(ShapeColour::Rgb(0xC00000)),
            head: Some(LineEnd { kind: "oval".into(), width: None, length: None }),
            tail: Some(LineEnd { kind: "triangle".into(), width: Some("med".into()), length: Some("med".into()) }),
            ..Default::default()
        };
    }
    // Flipped pictures and pictures inside groups (rows 88 on).
    let card = |id: u32, name: &str, crop: [i64; 4]| {
        let mut p = Shape::new(id, name.into(), ShapeKind::Picture, slot(0, 0, 0, 0));
        p.geometry = Some("rect".into());
        p.description = Some(format!("{name} (test card)"));
        p.media = Some(ShapePicture { image: Some(media("image/png", CARD_PNG)), svg: None, crop, link: None });
        p
    };
    const PW: i64 = 1_828_800;
    const PH: i64 = 1_143_000;
    let flips: [(&str, bool, bool, f64, [i64; 4]); 5] = [
        ("Pic flipH", true, false, 0.0, [0; 4]),
        ("Pic flipV", false, true, 0.0, [0; 4]),
        ("Pic flipH+V", true, true, 0.0, [0; 4]),
        ("Pic flipH rot 30 crop", true, false, 30.0, [10_000, 0, 30_000, 20_000]),
        ("Pic flipV rot 90", false, true, 90.0, [0; 4]),
    ];
    for (i, (name, flip_h, flip_v, degrees, crop)) in flips.into_iter().enumerate() {
        let (bw, bh) = around(PW, PH, degrees);
        let mut p = card(next, name, crop);
        next += 1;
        p.anchor = slot(i as i64 % 4, 90 + 8 * (i as i64 / 4), bw, bh);
        p.extent = (PW, PH);
        p.rotation = (degrees * 60_000.0) as i64;
        p.flip_horizontal = flip_h;
        p.flip_vertical = flip_v;
        shapes.push(p);
    }
    for (i, (name, flip_h, degrees)) in [("Group with picture", false, 0.0), ("Group flipH with picture", true, 0.0), ("Group rot 20 with picture", false, 20.0)].into_iter().enumerate() {
        let (gw, gh) = (2 * PW, PH + 600_000);
        let (bw, bh) = around(gw, gh, degrees);
        let mut group = Shape::new(next, name.into(), ShapeKind::Group, slot(1 + i as i64, 98, bw, bh));
        next += 1;
        group.extent = (gw, gh);
        group.child_extent = (gw, gh);
        group.flip_horizontal = flip_h;
        group.rotation = (degrees * 60_000.0) as i64;
        let mut picture = card(next, &format!("{name} card"), [0; 4]);
        next += 1;
        picture.anchor = group.anchor;
        picture.offset = (0, 0);
        picture.extent = (PW, PH);
        let mut flipped = card(next, &format!("{name} card flipV"), [0; 4]);
        next += 1;
        flipped.anchor = group.anchor;
        flipped.offset = (PW, 600_000);
        flipped.extent = (PW, PH / 2);
        flipped.flip_vertical = true;
        let mut label = Shape::new(next, format!("{name} label"), ShapeKind::TextBox, group.anchor);
        next += 1;
        label.geometry = Some("rect".into());
        label.offset = (PW, 0);
        label.extent = (PW, 600_000);
        label.text = Some(vec![name.into()]);
        label.fill = ShapeFill::None;
        label.line = ShapeLine { hidden: true, ..Default::default() };
        group.children = vec![picture, flipped, label];
        shapes.push(group);
    }
    shapes
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_2__shapes_paint3_workbook() {
    let base = load(SHAPES_BASE);
    let sheet = first_sheet(&base);
    let model = edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes: paint3_shapes() }]);
    let (saved, _) = save_model(&base, &model);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("DNACALC_WRITE_FIXTURE").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drawing/shapes-paint3.xlsx"), &saved).unwrap();
    }
    // The committed workbook is that save and reads back with each colour modifier, shadow and flip as made.
    let committed = load(SHAPES_PAINT3);
    let read = committed.sheets()[0].shapes();
    assert_eq!(read.unread, 0);
    let made = paint3_shapes();
    assert_eq!(read.shapes.len(), made.len());
    fn same(read: &Shape, made: &Shape) {
        assert_eq!((read.name.as_str(), read.kind, &read.geometry), (made.name.as_str(), made.kind, &made.geometry));
        assert_eq!((read.offset, read.extent, read.rotation), (made.offset, made.extent, made.rotation), "{}", made.name);
        assert_eq!((read.flip_horizontal, read.flip_vertical), (made.flip_horizontal, made.flip_vertical), "{}", made.name);
        assert_eq!(read.adjust, made.adjust, "{}", made.name);
        assert_eq!(read.fill, made.fill, "{}", made.name);
        assert_eq!(read.line.colour, made.line.colour, "{}", made.name);
        assert_eq!(read.shadow, made.shadow, "{}", made.name);
        assert_eq!(read.media.as_ref().map(|m| (m.crop, m.image.as_ref().map(|i| i.bytes.clone()))), made.media.as_ref().map(|m| (m.crop, m.image.as_ref().map(|i| i.bytes.clone()))), "{}", made.name);
        assert_eq!(read.children.len(), made.children.len(), "{}", made.name);
        for (r, m) in read.children.iter().zip(&made.children) {
            same(r, m);
        }
    }
    for (read, made) in read.shapes.iter().zip(&made) {
        same(read, made);
        assert_eq!(read.anchor, made.anchor, "{}", made.name);
    }
    // Spot checks that the made shapes hold what the names say.
    let by_name = |name: &str| made.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}"));
    assert!(matches!(&by_name("Mod accent1 shade50").fill, ShapeFill::Solid(ShapeColour::Modified(_, m)) if m == &[("shade".to_owned(), 50_000)]));
    assert_eq!(by_name("Shadow rot 30 with shape").shadow.as_ref().map(|s| s.rotate_with_shape), Some(true));
    assert_eq!(by_name("Group flipH with picture").children.len(), 3);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_8ari6__a_partial_guide_list_is_saved_complete() {
    // Excel 20527 repairs `<a:avLst>` of a hexagon that names adj without vf (bisect of shapes-paint2: anchor 42).
    let base = load(SHAPES_BASE);
    let sheet = first_sheet(&base);
    let mut shapes = Vec::new();
    let mut next = 2;
    let index = put(&mut shapes, &mut next, "hex", ShapeKind::Shape, "hexagon", (0, 56), (3 * CELL_W, 3 * CELL_H), 0.0);
    shapes[index].adjust = vec![("adj".to_owned(), 40_000)];
    let index = put(&mut shapes, &mut next, "callout", ShapeKind::Shape, "wedgeRoundRectCallout", (4, 56), (3 * CELL_W, 3 * CELL_H), 0.0);
    shapes[index].adjust = vec![("adj3".to_owned(), 40_000)];
    let model = edited(&base, vec![WorkbookOp::SetShapes { sheet, shapes }]);
    let (saved, _) = save_model(&base, &model);
    let part = part_text(&saved, "xl/drawings/dnaDrawing.xml");
    assert!(
        part.contains(r#"<a:avLst><a:gd name="adj" fmla="val 40000"/><a:gd name="vf" fmla="val 115470"/></a:avLst>"#),
        "{part}"
    );
    // The callout with adj3 alone (the failing anchor of shapes-paint3) lists adj1, adj2 and adj3.
    assert!(
        part.contains(r#"<a:avLst><a:gd name="adj1" fmla="val -20833"/><a:gd name="adj2" fmla="val 62500"/><a:gd name="adj3" fmla="val 40000"/></a:avLst>"#),
        "{part}"
    );
}

// dc-zjsg.2, fourth slice: shapes-paint4.xlsx (make-shapes-paint4.py, a drawing part written as Excel writes one)
// holds custom geometries, pattern fills, style references in other colours and turned rectangles. Each reads
// into the model, and an untouched save keeps the drawing and theme parts byte for byte and reads back the same.
const SHAPES_PAINT4: &[u8] = include_bytes!("fixtures/drawing/shapes-paint4.xlsx");

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_2__custom_geometry_patterns_and_style_references_read_and_survive_save() {
    use calc_doc::model::{GeometryCommand, ShapeFill};
    let loaded = load(SHAPES_PAINT4);
    let shapes = &loaded.sheets()[0].shapes().shapes;
    assert_eq!(shapes.len(), 5 + 8 + 3 + 4);
    let by = |name: &str| shapes.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}"));
    // Custom geometry: no preset, its paths with their own spaces and commands.
    let triangle = by("Freeform triangle");
    assert_eq!(triangle.geometry, None);
    let custom = triangle.custom_geometry.as_ref().unwrap();
    assert_eq!((custom.paths.len(), custom.paths[0].width, custom.paths[0].height), (1, Some(1000), Some(1000)));
    assert_eq!(custom.paths[0].commands.len(), 4);
    assert_eq!(custom.paths[0].commands[0], GeometryCommand::Move(("500".into(), "0".into())));
    assert_eq!(custom.text_rect, Some(["l".into(), "t".into(), "r".into(), "b".into()]));
    let open = by("Freeform open arrow").custom_geometry.as_ref().unwrap();
    assert_eq!(open.paths[0].fill.as_deref(), Some("none"));
    let disc = by("Freeform half disc from guides").custom_geometry.as_ref().unwrap();
    assert_eq!(disc.guides, [("unused".to_owned(), "*/ w 1 2".to_owned())]);
    assert_eq!(disc.paths[0].commands[1], GeometryCommand::Arc(["hc".into(), "vc".into(), "0".into(), "cd2".into()]));
    let curves = by("Freeform curves").custom_geometry.as_ref().unwrap();
    assert!(matches!(curves.paths[0].commands[1], GeometryCommand::Quad(_)));
    assert!(matches!(curves.paths[0].commands[2], GeometryCommand::Cubic(_)));
    assert_eq!(by("Freeform two paths, one unfilled").custom_geometry.as_ref().unwrap().paths.len(), 2);
    // Pattern fills with their colours.
    let ShapeFill::Pattern(pattern) = &by("Pattern dkUpDiag").fill else { panic!("a pattern") };
    assert_eq!(pattern.preset, "dkUpDiag");
    assert_eq!(pattern.foreground, Some(ShapeColour::Rgb(0xC00000)));
    assert_eq!(pattern.background, Some(ShapeColour::Rgb(0xFFFF00)));
    // Style references: index and colour of each, the font reference's colour.
    let style = by("Style accent6 line only").style.as_ref().unwrap();
    assert_eq!((style.line.index, style.fill.index), (3, 0));
    assert_eq!(style.line.colour, Some(ShapeColour::Scheme("accent6".into())));
    assert_eq!(style.font, Some(ShapeColour::Scheme("dk1".into())));
    assert_eq!(by("Rect rot 120").rotation, 120 * 60_000);
    // The theme's line styles, for lnRef.
    assert_eq!(loaded.theme_line_widths(), [6_350, 12_700, 19_050]);
    assert_eq!(*loaded.theme_fonts(), ["Calibri Light", "Calibri"]);
    // An untouched save keeps the parts as stored and reads back the same objects.
    let saved = save_untouched(SHAPES_PAINT4);
    for part_name in ["xl/drawings/drawing1.xml", "xl/theme/theme1.xml"] {
        assert_eq!(part(&saved, part_name), part(SHAPES_PAINT4, part_name), "{part_name}");
    }
    assert_eq!(&load(&saved).sheets()[0].shapes().shapes, shapes);
}

// dc-zjsg.9: kept-objects.xlsx (make-kept-objects.py) holds an equation, ink, a SmartArt diagram and an OLE object as
// Excel stores them. The equation is read as OMML; each of the others as what DNA Calc draws for it (the ink's fallback
// picture, the diagram's cached shapes, the OLE object's picture), marked kept; an untouched save keeps every part as stored.
const KEPT_OBJECTS: &[u8] = include_bytes!("fixtures/drawing/kept-objects.xlsx");

// dc-zjsg.9: equations as Excel stores them (make-equations.py): alone, among words, in a group.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_9__equations_are_read_where_excel_puts_them() {
    let bytes: &[u8] = include_bytes!("fixtures/drawing/equations.xlsx");
    let loaded = load(bytes);
    let read = loaded.sheets()[0].shapes();
    assert_eq!(read.unread, 0, "{:?}", read.unread_by);
    assert_eq!(read.shapes.iter().map(|s| (s.id, s.kept.as_deref())).collect::<Vec<_>>(), [(2, None), (3, None), (4, None), (5, None)]);
    let held = |shape: &calc_doc_model::Shape| -> Vec<(usize, usize, String, String, Option<i64>)> {
        shape.equations.iter().map(|e| (e.paragraph, e.at, e.markup.local.clone(), e.linear.clone(), e.size)).collect()
    };
    let equation = |paragraph, at, local: &str, linear: &str, size| (paragraph, at, local.to_owned(), linear.to_owned(), Some(size));
    assert_eq!(held(&read.shapes[0]), [equation(0, 0, "oMathPara", "(𝑎+𝑏)/2", 1100)]);
    // The text is that of the words, and each equation has its place in it.
    assert_eq!(read.shapes[1].text.as_deref(), Some(&["Above".to_owned(), "The mean  and the square .".to_owned()][..]));
    assert_eq!(held(&read.shapes[1]), [equation(1, 9, "oMath", "(𝑎+𝑏)/2", 1100), equation(1, 25, "oMath", "𝑥^2", 1400)]);
    assert_eq!(read.shapes[1].equations[1].colour, Some(ShapeColour::Rgb(0xC00000)));
    assert_eq!(held(&read.shapes[2]), [equation(0, 0, "oMath", "𝐱=▭𝑦", 1100)]);
    let group = &read.shapes[3];
    assert_eq!(group.children.iter().map(|s| s.id).collect::<Vec<_>>(), [6, 7]);
    assert_eq!(held(&group.children[1]), [equation(0, 0, "oMath", "(𝑎+𝑏)/2", 1100)]);
    let saved = save_untouched(bytes);
    assert_eq!(part(&saved, "xl/drawings/drawing1.xml"), part(bytes, "xl/drawings/drawing1.xml"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_9__ink_smartart_and_ole_objects_are_kept_and_drawn_from_their_fallbacks() {
    let loaded = load(KEPT_OBJECTS);
    let read = loaded.sheets()[0].shapes();
    assert_eq!(read.unread, 0, "{:?}", read.unread_by);
    let kinds: Vec<_> = read.shapes.iter().map(|s| (s.id, s.name.as_str(), s.kind, s.kept.as_deref(), s.hidden)).collect();
    assert_eq!(
        kinds,
        [
            (2, "TextBox 1", ShapeKind::TextBox, None, false),
            (3, "Ink 2", ShapeKind::Picture, Some("ink"), false),
            (4, "Diagram 3", ShapeKind::Group, Some("SmartArt"), false),
            (1025, "Object 1", ShapeKind::Shape, None, true),
            (1025, "Object 1", ShapeKind::Picture, Some("OLE object"), false),
        ]
    );
    // The equation: the Choice's OMML, the Fallback's line of text.
    let equation = &read.shapes[0];
    assert_eq!(equation.fill, ShapeFill::Solid(ShapeColour::Scheme("lt1".into())));
    assert_eq!(equation.equations.len(), 1);
    assert_eq!(equation.equations[0].linear, "𝑎/𝑏+𝑥^2+√𝑦+∑_(𝑖=1)^𝑛▒𝑖 (■8(1&0@0&1))");
    let math = &equation.equations[0].markup;
    assert_eq!(math.local, "oMathPara");
    let omath = math.child("oMath").unwrap();
    assert_eq!(omath.children.iter().map(|c| c.local.as_str()).collect::<Vec<_>>(), ["f", "r", "sSup", "r", "rad", "r", "nary", "d"]);
    let nary = omath.child("nary").unwrap();
    assert_eq!(nary.child("naryPr").unwrap().child("chr").unwrap().attribute("m:val"), Some("\u{2211}"));
    // Ink: the Fallback picture.
    assert_eq!(read.shapes[1].media.as_ref().unwrap().image.as_ref().unwrap().part, "xl/media/image2.png");
    // SmartArt: the five shapes of the cached diagram drawing, in the frame's space.
    let diagram = &read.shapes[2];
    assert_eq!(diagram.child_extent, (512 * 9525, 160 * 9525));
    let geometries: Vec<_> = diagram.children.iter().map(|c| c.geometry.as_deref().unwrap()).collect();
    assert_eq!(geometries, ["roundRect", "rightArrow", "roundRect", "rightArrow", "roundRect"]);
    assert_eq!(diagram.children[2].text.as_deref(), Some(&["Build".to_owned()][..]));
    assert_eq!(diagram.children[2].offset, (192 * 9525, 30 * 9525));
    // The OLE object: its picture from the sheet's relationship, its program as the description.
    let ole = &read.shapes[4];
    let media = ole.media.as_ref().unwrap();
    assert_eq!((media.image.as_ref().unwrap().part.as_str(), ole.description.as_deref()), ("xl/media/image3.png", Some("Package")));
    assert_eq!(ole.anchor, cells(at(11, 8), at(13, 13)));
    // An untouched save keeps every part as stored, and reads back the same objects.
    let saved = save_untouched(KEPT_OBJECTS);
    for part_name in [
        "xl/worksheets/sheet1.xml",
        "xl/drawings/drawing1.xml",
        "xl/drawings/_rels/drawing1.xml.rels",
        "xl/drawings/vmlDrawing1.vml",
        "xl/ink/ink1.xml",
        "xl/diagrams/data1.xml",
        "xl/diagrams/drawing1.xml",
        "xl/embeddings/Package1.bin",
        "xl/media/image2.png",
        "xl/media/image3.png",
    ] {
        assert_eq!(part(&saved, part_name), part(KEPT_OBJECTS, part_name), "{part_name}");
    }
    assert_eq!(&load(&saved).sheets()[0].shapes().shapes, &read.shapes);
    // dw3 Windows item 1: Excel requires the oleObject relationship type and a valid CFBF compound file.
    let sheet_rels = String::from_utf8(part(KEPT_OBJECTS, "xl/worksheets/_rels/sheet1.xml.rels").unwrap()).unwrap();
    assert!(sheet_rels.contains("/relationships/oleObject\" Target=\"../embeddings/Package1.bin\""), "{sheet_rels}");
    let ole_bin = part(KEPT_OBJECTS, "xl/embeddings/Package1.bin").unwrap();
    assert!(ole_bin.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]), "not CFBF: {:?}", &ole_bin[..ole_bin.len().min(8)]);
}

/// Excel 2007 says only in the legacy drawing where an embedded object or an ActiveX control stands and what it looks like.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn objects_of_an_excel_2007_file_stand_where_its_legacy_drawing_says() {
    for (bytes, properties) in [(KEPT_OBJECTS, "objectPr"), (ACTIVEX_CONTROLS, "controlPr")] {
        let sheet = String::from_utf8(part(bytes, "xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let start = format!("<{properties}");
        let mut rest = sheet.split(start.as_str());
        let first = rest.next().unwrap().to_owned();
        let old = rest.fold(first, |kept, own| kept + own.split_once(&format!("</{properties}>")).unwrap().1);
        assert_ne!(old, sheet);
        let old = with_part(bytes, "xl/worksheets/sheet1.xml", old.as_bytes());
        let look = |bytes: &[u8]| -> Vec<_> {
            let loaded = load(bytes);
            let kept = loaded.sheets()[0].shapes().shapes.iter().filter(|shape| matches!(shape.kept.as_deref(), Some("OLE object" | "ActiveX control")));
            kept.map(|own| {
                let image = own.media.as_ref().unwrap().image.as_ref().map(|image| image.part.clone());
                (own.id, own.name.clone(), own.anchor, own.edit_as.clone(), own.description.clone(), image)
            }).collect()
        };
        assert_eq!(look(&old).len(), 1);
        assert_eq!(look(&old), look(bytes));
        assert_eq!(load(&save_untouched(&old)).sheets()[0].shapes().shapes, load(&old).sheets()[0].shapes().shapes);
    }
}

// dc-zjsg.8 (dz1): activex-controls.xlsx (make-form-controls.py, second output) holds one ActiveX command button and
// no DrawingML part, only the legacy drawing: the control reads as a kept picture of its `controlPr` image at its
// anchor, and an untouched save keeps the sheet, the ActiveX parts and the image as stored.
const ACTIVEX_CONTROLS: &[u8] = include_bytes!("fixtures/drawing/activex-controls.xlsx");

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dz1_dc_zjsg_8__an_activex_control_on_a_sheet_without_a_drawing_reads_as_its_kept_picture() {
    let loaded = load(ACTIVEX_CONTROLS);
    let read = loaded.sheets()[0].shapes();
    let kinds: Vec<_> = read.shapes.iter().map(|s| (s.id, s.name.as_str(), s.kind, s.kept.as_deref(), s.hidden)).collect();
    assert_eq!(kinds, [(1025, "CommandButton1", ShapeKind::Picture, Some("ActiveX control"), false)]);
    assert!(read.controls.is_empty());
    let button = &read.shapes[0];
    assert_eq!(button.anchor, cells(at(1, 2), at(3, 4)));
    let image = button.media.as_ref().unwrap().image.as_ref().unwrap();
    assert_eq!((image.part.as_str(), image.content_type.as_str()), ("xl/media/image1.png", "image/png"));
    let saved = save_untouched(ACTIVEX_CONTROLS);
    for part_name in [
        "xl/worksheets/sheet1.xml",
        "xl/worksheets/_rels/sheet1.xml.rels",
        "xl/drawings/vmlDrawing1.vml",
        "xl/activeX/activeX1.xml",
        "xl/activeX/_rels/activeX1.xml.rels",
        "xl/activeX/activeX1.bin",
        "xl/media/image1.png",
    ] {
        assert_eq!(part(&saved, part_name), part(ACTIVEX_CONTROLS, part_name), "{part_name}");
    }
    assert_eq!(&load(&saved).sheets()[0].shapes().shapes, &read.shapes);
}

// dc-zjsg.7: sparklines.xlsx (make-sparklines.py) holds five sparkline groups in the worksheet's x14 extension. Each
// reads with its look and sparklines; an untouched save keeps the worksheet part as stored.
const SPARKLINES: &[u8] = include_bytes!("fixtures/drawing/sparklines.xlsx");

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_7__sparkline_groups_read_and_survive_save() {
    let loaded = load(SPARKLINES);
    let groups = loaded.sheets()[0].sparklines();
    assert_eq!(groups.len(), 5);
    let kinds: Vec<_> = groups.iter().map(|g| (g.kind.as_deref(), g.sparklines.len())).collect();
    assert_eq!(kinds, [(None, 2), (Some("column"), 2), (Some("stacked"), 1), (None, 1), (None, 1)]);
    assert_eq!((groups[4].date_axis, groups[4].dates.as_deref()), (true, Some("Spark!A9:E9")));
    let line = &groups[0];
    assert!(line.markers && line.high && line.low && !line.negative);
    assert_eq!(line.empty_cells.as_deref(), Some("gap"));
    assert_eq!((line.sparklines[1].data.as_str(), line.sparklines[1].cell.as_str()), ("Spark!A3:E3", "F3"));
    let series = line.colour("colorSeries").unwrap();
    assert_eq!((series.theme.as_deref(), series.tint.as_deref()), (Some("4"), Some("-0.499984740745262")));
    assert_eq!(groups[1].min_axis.as_deref(), Some("group"));
    assert!(groups[1].axis && groups[1].negative);
    let custom = &groups[3];
    assert_eq!((custom.manual_min.as_deref(), custom.manual_max.as_deref(), custom.line_weight.as_deref()), (Some("0"), Some("10"), Some("2.25")));
    let sheet = first_sheet(&loaded);
    assert_eq!(loaded.model().definitions().sparklines(sheet), groups);
    let saved = save_untouched(SPARKLINES);
    assert_eq!(part(&saved, "xl/worksheets/sheet1.xml"), part(SPARKLINES, "xl/worksheets/sheet1.xml"));
    assert_eq!(load(&saved).sheets()[0].sparklines(), groups);
}

// dc-zjsg.8: form-controls.xlsx (make-form-controls.py) holds the nine legacy form controls as Excel 2010+ stores
// them. Each reads with its anchor, ctrlProp properties and the caption of its hidden drawing shape; an untouched save
// keeps the sheet, the ctrlProp parts and the VML as stored.
const FORM_CONTROLS: &[u8] = include_bytes!("fixtures/drawing/form-controls.xlsx");

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_8__form_controls_read_with_their_properties_and_captions() {
    let loaded = load(FORM_CONTROLS);
    let read = loaded.sheets()[0].shapes();
    let kinds: Vec<_> = read.controls.iter().map(|c| (c.id, c.kind.as_str(), c.caption.as_deref())).collect();
    assert_eq!(
        kinds,
        [
            (1025, "Button", Some("Run")),
            (1026, "CheckBox", Some("Include tax")),
            (1027, "Radio", Some("Monthly")),
            (1028, "Radio", Some("Yearly")),
            (1029, "List", None),
            (1030, "Scroll", None),
            (1031, "Spin", None),
            (1032, "Drop", None),
            (1033, "GBox", Some("Options")),
            (1034, "Label", Some("A label")),
            (1035, "Radio", Some("Weekly")),
            (1036, "Radio", Some("Daily")),
        ]
    );
    let check = &read.controls[1];
    assert_eq!((check.checked.as_deref(), check.link.as_deref()), (Some("Checked"), Some("$B$2")));
    assert_eq!(check.anchor, cells(at(6, 4), at(8, 5)));
    assert_eq!(read.controls[0].macro_name.as_deref(), Some("[0]!Button1_Click"));
    let list = &read.controls[4];
    assert_eq!((list.range.as_deref(), list.selected), (Some("$D$2:$D$5"), Some(3)));
    let scroll = &read.controls[5];
    assert_eq!((scroll.value, scroll.max, scroll.page, scroll.horizontal), (Some(30), Some(100), Some(10), true));
    // The hidden drawing shapes stay hidden objects of the drawing.
    assert!(read.shapes.iter().all(|s| s.hidden));
    let saved = save_untouched(FORM_CONTROLS);
    for part_name in ["xl/worksheets/sheet1.xml", "xl/ctrlProps/ctrlProp2.xml", "xl/drawings/vmlDrawing1.vml", "xl/drawings/drawing1.xml"] {
        assert_eq!(part(&saved, part_name), part(FORM_CONTROLS, part_name), "{part_name}");
    }
    assert_eq!(load(&saved).sheets()[0].shapes().controls, read.controls);
}

fn scroll_bar() -> calc_doc::model::FormControl {
    calc_doc::model::FormControl {
        id: 1025,
        name: "Scroll Bar 1".into(),
        anchor: ChartAnchor::TwoCell {
            from: DrawingPoint { column: 4, column_offset: 0, row: 3, row_offset: 0 },
            to: DrawingPoint { column: 5, column_offset: 0, row: 12, row_offset: 0 },
        },
        edit_as: None,
        kind: "Scroll".into(),
        caption: None,
        hidden: false,
        checked: None,
        link: Some("$B$4".into()),
        range: None,
        value: Some(3),
        min: Some(1),
        max: Some(30),
        increment: Some(1),
        page: Some(5),
        selected: None,
        drop_lines: None,
        horizontal: false,
        flat: false,
        macro_name: None,
        prints: true,
        locked: true,
        disabled: false,
        description: None,
        lock_aspect: false,
        look: Default::default(),
        list: Default::default(),
    }
}

/// dc-e7rzb: a scroll bar authored with `SetControls` is written as a control, its ctrlProp and the legacy drawing, and
/// reads back with every field; a second save of the result keeps it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e7rzb__a_new_scroll_bar_round_trips() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    assert!(loaded.sheets()[0].shapes().controls.is_empty());
    let control = scroll_bar();
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: vec![control.clone()] }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    assert_eq!(again.sheets()[0].shapes().controls, [control.clone()]);
    assert_eq!(again.model().definitions().controls(sheet), [control.clone()]);
    // The drawing's own shapes are untouched.
    assert_eq!(again.sheets()[0].shapes().shapes.len(), loaded.sheets()[0].shapes().shapes.len());
    let model = edited(&again, vec![]);
    let (saved, _) = save_model(&again, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, [control]);
}

fn two_cell(from: (u32, u32), to: (u32, u32)) -> ChartAnchor {
    let point = |(column, row): (u32, u32)| DrawingPoint { column, column_offset: 0, row, row_offset: 0 };
    ChartAnchor::TwoCell { from: point(from), to: point(to) }
}

fn plain_control(id: u32, kind: &str, from: (u32, u32), to: (u32, u32)) -> calc_doc::model::FormControl {
    calc_doc::model::FormControl {
        id,
        name: format!("{kind} {}", id - 1024),
        anchor: two_cell(from, to),
        edit_as: None,
        kind: kind.into(),
        caption: None,
        hidden: false,
        checked: None,
        link: None,
        range: None,
        value: None,
        min: None,
        max: None,
        increment: None,
        page: None,
        selected: None,
        drop_lines: None,
        horizontal: false,
        flat: false,
        macro_name: None,
        prints: true,
        locked: true,
        disabled: false,
        description: None,
        lock_aspect: false,
        look: Default::default(),
        list: Default::default(),
    }
}

/// dc-yddnw: check boxes, option buttons, list and combo boxes, group boxes and labels authored with `SetControls`
/// read back with every field, captions included, and a second save keeps them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yddnw__the_other_control_kinds_round_trip() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut group = plain_control(1025, "GBox", (6, 1), (9, 8));
    group.caption = Some("Pick <one> & more".into());
    let mut check = plain_control(1026, "CheckBox", (1, 1), (3, 2));
    (check.caption, check.checked, check.link) = (Some("Show totals".into()), Some("Checked".into()), Some("$B$1".into()));
    let mut radio = plain_control(1027, "Radio", (7, 2), (9, 3));
    (radio.caption, radio.link) = (Some("Red".into()), Some("$B$2".into()));
    let mut radio2 = plain_control(1028, "Radio", (7, 4), (9, 5));
    (radio2.caption, radio2.checked, radio2.link) = (Some("Blue".into()), Some("Mixed".into()), Some("$B$2".into()));
    let mut list = plain_control(1029, "List", (1, 3), (3, 9));
    (list.range, list.selected, list.link) = (Some("$D$1:$D$5".into()), Some(2), Some("$B$3".into()));
    let mut combo = plain_control(1030, "Drop", (1, 10), (3, 11));
    (combo.range, combo.selected, combo.drop_lines, combo.flat) = (Some("$D$1:$D$5".into()), Some(1), Some(8), true);
    let mut label = plain_control(1031, "Label", (4, 1), (5, 2));
    label.caption = Some("Choose".into());
    let controls = vec![group, check, radio, radio2, list, combo, label];
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    assert_eq!(again.sheets()[0].shapes().controls, controls);
    let vml = String::from_utf8(part(&saved, "xl/drawings/vmlDrawing.vml").expect("the legacy drawing")).unwrap();
    assert_eq!(vml.matches("<x:FirstButton/>").count(), 1, "the radios of the group box and none: {vml}");
    let model = edited(&again, vec![]);
    let (saved, _) = save_model(&again, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
}

/// dc-e7rzb / dc-yddnw, measured in Excel 16.0.20625: a `controlPr` anchor whose `col`, `colOff`, `row`, `rowOff` are in the
/// worksheet namespace makes Excel refuse the whole file (Workbooks.Open fails with 0x800A03EC); they belong to the
/// spreadsheetDrawing namespace, as in a file Excel writes (`<from><xdr:col>`), and the prefix must be declared.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e7rzb__a_control_anchor_is_in_the_drawing_namespace() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut scroll = plain_control(1025, "Scroll", (3, 3), (4, 4));
    (scroll.link, scroll.value, scroll.min, scroll.max) = (Some("$B$4".into()), Some(3), Some(1), Some(30));
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: vec![scroll] }]);
    let (saved, _) = save_model(&loaded, &model);
    let xml = String::from_utf8(part(&saved, "xl/worksheets/sheet1.xml").expect("the sheet")).unwrap();
    let anchor = &xml[xml.find("<anchor").expect("a control anchor")..xml.find("</anchor>").expect("its end")];
    assert!(anchor.contains("<xdr:col>3</xdr:col>") && anchor.contains("<xdr:rowOff>0</xdr:rowOff>"), "{anchor}");
    assert!(!anchor.contains("<col>") && !anchor.contains("<row>"), "{anchor}");
    let declared = "xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"";
    assert!(anchor.contains(declared) || xml[..xml.find("<anchor").unwrap()].contains(declared), "the xdr prefix is declared: {anchor}");
    assert_eq!(load(&saved).sheets()[0].shapes().controls.len(), 1);
}

/// dc-yddnw: a field a kind does not have is refused, naming the bead.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yddnw__a_field_the_kind_lacks_is_refused() {
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut label = plain_control(1025, "Label", (1, 1), (2, 2));
    label.checked = Some("Checked".into());
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: vec![label] }]);
    let plan = calc_doc::prepare_save(&loaded.snapshot(&model), &calc_doc::SavePolicy::default());
    let refused = plan.err().expect("refused").to_string();
    assert!(refused.contains("dc-wgh7b"), "{refused}");
}

fn stored_text(saved: &[u8], name: &str) -> String {
    String::from_utf8(part(saved, name).unwrap_or_else(|| panic!("{name} is in the package"))).unwrap()
}

/// dc-yddnw: changed fields of stored controls are written in the sheet, the ctrlProp, the legacy drawing and the
/// hidden drawing shape; every control left alone keeps its bytes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yddnw__editing_stored_controls_rewrites_only_what_changed() {
    let loaded = load(FORM_CONTROLS);
    let sheet = first_sheet(&loaded);
    let mut controls = loaded.model().definitions().controls(sheet).to_vec();
    controls[0].macro_name = Some("[0]!Other_Click".into());
    controls[0].name = "Run button".into();
    controls[1].caption = Some("Include VAT <20%>".into());
    controls[1].checked = Some("Mixed".into());
    controls[5].value = Some(55);
    controls[5].horizontal = false;
    controls[5].link = Some("$C$5".into());
    controls[5].anchor = cells(at(10, 8), at(13, 9));
    controls[4].selected = Some(1);
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    assert_eq!(again.sheets()[0].shapes().controls, controls);
    // The scroll bar's ctrlProp has the new value and no `horiz`; the spinner's is as stored.
    let scroll = stored_text(&saved, "xl/ctrlProps/ctrlProp6.xml");
    assert!(scroll.contains("val=\"55\"") && scroll.contains("fmlaLink=\"$C$5\"") && !scroll.contains("horiz"), "{scroll}");
    for same in [7, 8, 9, 10, 11, 12] {
        let name = format!("xl/ctrlProps/ctrlProp{same}.xml");
        assert_eq!(part(&saved, &name), part(FORM_CONTROLS, &name), "{name}");
    }
    let vml = stored_text(&saved, "xl/drawings/vmlDrawing1.vml");
    assert!(vml.contains("<x:Anchor>10, 0, 8, 0, 13, 0, 9, 0</x:Anchor>") && vml.contains("<x:Checked>2</x:Checked>"), "{vml}");
    let drawing = stored_text(&saved, "xl/drawings/drawing1.xml");
    assert!(drawing.contains("Include VAT &lt;20%&gt;") && drawing.contains("name=\"Run button\""), "{drawing}");
    // A second save of the result keeps it.
    let model = edited(&again, vec![]);
    let (twice, _) = save_model(&again, &model);
    assert_eq!(load(&twice).sheets()[0].shapes().controls, controls);
}

/// dc-3zb90: a button's font and the place of its caption, of a new button and of a stored one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3zb90__the_font_of_a_button_round_trips() {
    let font = |face: &str, size, bold, colour| calc_doc::model::ControlFont {
        face: face.into(), size, bold, italic: bold, underline: bold, strike: false, colour,
    };
    let loaded = load(WORKBOOK);
    let sheet = first_sheet(&loaded);
    let mut button = plain_control(1025, "Button", (1, 1), (3, 3));
    button.caption = Some("Go & stop".into());
    button.look.font = Some(font("Arial", 1450, true, 0xC0_10_20));
    (button.look.across, button.look.down) = (Some("center".into()), Some("bottom".into()));
    let mut plain = plain_control(1026, "Button", (1, 4), (3, 5));
    plain.caption = Some("Plain".into());
    let mut controls = vec![button, plain];
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    assert_eq!(again.sheets()[0].shapes().controls, controls);
    // Changed where it is stored now, with the caption.
    controls[0].look.font = Some(font("Calibri", 1100, false, 0));
    controls[0].look.across = Some("right".into());
    controls[1].look.font = Some(font("Segoe UI", 900, true, 0xFF));
    controls[1].caption = Some("Plainer".into());
    let model = edited(&again, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&again, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);

    // A control whose font only the hidden shape of the drawing states.
    let loaded = load(FORM_CONTROLS);
    let sheet = first_sheet(&loaded);
    let mut controls = loaded.model().definitions().controls(sheet).to_vec();
    assert_eq!(controls[0].look, calc_doc::model::ControlLook {
        font: Some(font("Segoe UI", 800, false, 0)), across: Some("left".into()), down: Some("center".into()),
    });
    controls[0].look.font = Some(font("Arial", 1200, true, 0x00_80_00));
    controls[0].look.across = Some("center".into());
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
}

/// dc-yddnw: a removed stored control leaves the sheet, its ctrlProp part and relationship, the legacy drawing and the
/// hidden drawing shape; removing them all takes the `controls` element and the legacy drawing with them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yddnw__removing_stored_controls() {
    let loaded = load(FORM_CONTROLS);
    let sheet = first_sheet(&loaded);
    let stored = loaded.model().definitions().controls(sheet).to_vec();
    let kept: Vec<_> = stored.iter().filter(|c| c.id != 1030 && c.id != 1026).cloned().collect();
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: kept.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, kept);
    assert!(part(&saved, "xl/ctrlProps/ctrlProp6.xml").is_none() && part(&saved, "xl/ctrlProps/ctrlProp2.xml").is_none());
    assert!(part(&saved, "xl/ctrlProps/ctrlProp1.xml").is_some());
    assert!(!stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("_x0000_s1030"));
    assert!(!stored_text(&saved, "xl/drawings/drawing1.xml").contains("id=\"1026\""));
    // All of them.
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: Vec::new() }]);
    let (saved, _) = save_model(&loaded, &model);
    let none = load(&saved);
    assert!(none.sheets()[0].shapes().controls.is_empty());
    let sheet_xml = stored_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(!sheet_xml.contains("<controls") && !sheet_xml.contains("legacyDrawing"), "{sheet_xml}");
    assert!(part(&saved, "xl/drawings/vmlDrawing1.vml").is_none() && part(&saved, "xl/ctrlProps/ctrlProp1.xml").is_none());
}

/// dc-wgh7b: controls added beside stored ones get a ctrlProp part, a relationship, a `controls` entry and a legacy
/// drawing shape; the stored controls keep their bytes, and an added control can sit beside a removed one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_wgh7b__a_control_added_beside_stored_ones() {
    let loaded = load(FORM_CONTROLS);
    let sheet = first_sheet(&loaded);
    let stored = loaded.model().definitions().controls(sheet).to_vec();
    let mut check = plain_control(1100, "CheckBox", (20, 20), (22, 21));
    (check.caption, check.checked, check.link) = (Some("Extra <one>".into()), Some("Checked".into()), Some("$B$9".into()));
    let mut controls = stored.clone();
    controls.push(check);
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
    for same in [1, 2, 6, 7] {
        let name = format!("xl/ctrlProps/ctrlProp{same}.xml");
        assert_eq!(part(&saved, &name), part(FORM_CONTROLS, &name), "{name}");
    }
    assert!(stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("_x0000_s1100"));
    // Beside a removed one.
    let mut swapped: Vec<_> = stored.iter().filter(|c| c.id != 1030).cloned().collect();
    swapped.push(controls[controls.len() - 1].clone());
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: swapped.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, swapped);
    // A second save of the result keeps it.
    let again = load(&saved);
    let model = edited(&again, vec![]);
    let (twice, _) = save_model(&again, &model);
    assert_eq!(load(&twice).sheets()[0].shapes().controls, swapped);
}

/// dc-wgh7b: a stored control whose kind or id changes is the old one removed and the new one added.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_wgh7b__a_stored_control_changes_kind_or_id() {
    let loaded = load(FORM_CONTROLS);
    let sheet = first_sheet(&loaded);
    let stored = loaded.model().definitions().controls(sheet).to_vec();
    let mut controls = stored.clone();
    let mut label = plain_control(controls[1].id, "Label", (1, 1), (2, 2));
    label.caption = Some("Was a check box".into());
    controls[1] = label;
    controls[0].id = 1111;
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    let mut read = again.sheets()[0].shapes().controls.clone();
    let mut want = controls.clone();
    read.sort_by_key(|c| c.id);
    want.sort_by_key(|c| c.id);
    assert_eq!(read, want);
    let vml = stored_text(&saved, "xl/drawings/vmlDrawing1.vml");
    assert!(vml.contains("_x0000_s1111") && !vml.contains("_x0000_s1025\""), "{vml}");
}

const NOTES: &[u8] = include_bytes!("fixtures/dc_5sr/features.xlsx");

/// dc-wgh7b: controls authored on a sheet that has notes share the sheet's legacy drawing; the notes' shapes stay.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_wgh7b__controls_on_a_sheet_with_notes() {
    let loaded = load(NOTES);
    let sheet = first_sheet(&loaded);
    let mut check = plain_control(1100, "CheckBox", (20, 20), (22, 21));
    (check.caption, check.link) = (Some("With notes".into()), Some("$B$9".into()));
    let controls = vec![check];
    let model = edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]);
    let (saved, _) = save_model(&loaded, &model);
    let again = load(&saved);
    assert_eq!(again.sheets()[0].shapes().controls, controls);
    let vml = stored_text(&saved, "xl/drawings/vmlDrawing1.vml");
    assert!(vml.contains("_x0000_s1025") && vml.contains("_x0000_s1100") && vml.contains("_x0000_t201"), "{vml}");
    assert_eq!(part(&saved, "xl/comments1.xml"), part(NOTES, "xl/comments1.xml"));
    let model = edited(&again, vec![]);
    let (twice, _) = save_model(&again, &model);
    assert_eq!(load(&twice).sheets()[0].shapes().controls, controls);
}

/// A button and a note as XlsxWriter 3.3.5 writes them: no `controls`, no ctrlProp part, only the legacy drawing.
const LEGACY_CONTROLS: &[u8] = include_bytes!("fixtures/drawing/legacy-controls.xlsx");

/// Forms controls in the form Excel 2007 gives their legacy drawing: the shape's name in `id` (its identifier in
/// `o:spid`), a caption broken over lines, and what each kind holds.
/// Excel refuses a file whose comments part has a comment without its Note shape here.
const LEGACY_2007: &str = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel">
 <o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout>
 <v:shape id="Run_x0020_it" o:spid="_x0000_s1025" type="#_x0000_t201" style='position:absolute;z-index:1' o:button="t">
  <v:textbox><div style='text-align:center'><font face="Calibri" size="220" color="#000000">Make the
  report</font></div></v:textbox>
  <x:ClientData ObjectType="Button"><x:Anchor>
    2, 3, 3, 4, 4, 5, 5, 6</x:Anchor><x:PrintObject>False</x:PrintObject><x:FmlaMacro>[0]!Report</x:FmlaMacro></x:ClientData></v:shape>
 <v:shape id="_x0000_s1026" type="#_x0000_t201" style='position:absolute;visibility:hidden'>
  <v:textbox><div><font>Tick</font></div></v:textbox>
  <x:ClientData ObjectType="Checkbox"><x:Anchor>2, 0, 6, 0, 4, 0, 7, 0</x:Anchor><x:Checked>1</x:Checked><x:FmlaLink>$B$2</x:FmlaLink><x:NoThreeD/></x:ClientData></v:shape>
 <v:shape id="_x0000_s1027" type="#_x0000_t201" style='position:absolute'>
  <x:ClientData ObjectType="Scroll"><x:Anchor>2, 0, 8, 0, 4, 0, 9, 0</x:Anchor><x:FmlaLink>$B$3</x:FmlaLink><x:Val>30</x:Val><x:Min>0</x:Min><x:Max>100</x:Max><x:Inc>1</x:Inc><x:Page>10</x:Page><x:Horiz/></x:ClientData></v:shape>
 <v:shape id="_x0000_s1028" type="#_x0000_t201" style='position:absolute'>
  <x:ClientData ObjectType="Drop"><x:Anchor>2, 0, 10, 0, 4, 0, 11, 0</x:Anchor><x:FmlaRange>$D$2:$D$5</x:FmlaRange><x:Sel>2</x:Sel><x:DropStyle>Combo</x:DropStyle><x:DropLines>8</x:DropLines></x:ClientData></v:shape>
 <v:shape id="_x0000_s1029" type="#_x0000_t75" style='position:absolute'><x:ClientData ObjectType="Pict"><x:Anchor>2, 0, 12, 0, 4, 0, 13, 0</x:Anchor></x:ClientData></v:shape>
 <v:shape id="_x0000_s1030" type="#_x0000_t202" style='position:absolute;visibility:hidden'><x:ClientData ObjectType="Note"><x:Anchor>1, 15, 0, 2, 3, 15, 3, 16</x:Anchor><x:Row>0</x:Row><x:Column>0</x:Column></x:ClientData></v:shape>
</xml>"##;

/// dc-wgh7b: Excel 2007 and XlsxWriter state a Forms control only in the legacy drawing; it is read from there, and an
/// untouched save keeps the parts as stored.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_wgh7b__controls_only_in_the_legacy_drawing_are_read() {
    let loaded = load(LEGACY_CONTROLS);
    let [button] = &loaded.sheets()[0].shapes().controls[..] else { panic!("one button, and no control for the note") };
    assert_eq!((button.kind.as_str(), button.caption.as_deref(), button.macro_name.as_deref()), ("Button", Some("Make Monday report"), Some("[0]!MondayReport")));
    assert_eq!(button.name, format!("Button {}", button.id - 1024));
    let ChartAnchor::TwoCell { from, .. } = &button.anchor else { panic!("anchored between two cells") };
    assert_eq!((from.column, from.row, button.prints, button.hidden), (2, 3, false, false));
    let (saved, _) = save_model(&loaded, &edited(&loaded, vec![]));
    for name in ["xl/worksheets/sheet1.xml", "xl/drawings/vmlDrawing1.vml"] {
        assert_eq!(part(&saved, name), part(LEGACY_CONTROLS, name), "{name}");
    }

    let loaded = load(&with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", LEGACY_2007.as_bytes()));
    let [button, check, scroll, drop] = &loaded.sheets()[0].shapes().controls[..] else { panic!("four controls") };
    assert_eq!((button.name.as_str(), button.caption.as_deref()), ("Run it", Some("Make the report")));
    let (from, to) = (
        DrawingPoint { column: 2, column_offset: 3 * 9525, row: 3, row_offset: 4 * 9525 },
        DrawingPoint { column: 4, column_offset: 5 * 9525, row: 5, row_offset: 6 * 9525 },
    );
    assert_eq!(button.anchor, cells(from, to));
    assert_eq!((check.name.as_str(), check.kind.as_str(), check.checked.as_deref()), ("Check Box 2", "CheckBox", Some("Checked")));
    assert!(check.hidden && check.flat && check.prints);
    assert_eq!((check.caption.as_deref(), check.link.as_deref()), (Some("Tick"), Some("$B$2")));
    assert_eq!((scroll.value, scroll.min, scroll.max, scroll.increment, scroll.page), (Some(30), Some(0), Some(100), Some(1), Some(10)));
    assert!(scroll.horizontal);
    assert_eq!((drop.range.as_deref(), drop.selected, drop.drop_lines), (Some("$D$2:$D$5"), Some(2), Some(8)));
}

/// Excel ends a line of a caption with `<br>` alone, and some files hold a place left of its cell. The other controls of the
/// sheet are read as well, and cells under them can be sorted, for which every place must be known.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_legacy_caption_with_a_line_break_is_read() {
    let drawing = LEGACY_2007.replacen("Make the\n", "Make the<br>\n", 1).replacen("2, 0, 10, 0", "2, -18600, 10, 0", 1);
    assert!(drawing.contains("<br>") && drawing.contains("-18600"));
    let loaded = load(&with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", drawing.as_bytes()));
    let [button, _, _, drop] = &loaded.sheets()[0].shapes().controls[..] else { panic!("four controls") };
    assert_eq!(button.caption.as_deref(), Some("Make the\nreport"));
    let ChartAnchor::TwoCell { from, .. } = &drop.anchor else { panic!("anchored between two cells") };
    assert_eq!((from.column, from.column_offset), (2, -18600 * 9525));
    assert!(loaded.sheet_places(loaded.sheets()[0].id()).is_some());

    // A new caption with lines is read again as written, and replaces a caption of several lines.
    let sheet = first_sheet(&loaded);
    let mut controls = loaded.model().definitions().controls(sheet).to_vec();
    controls[0].caption = Some("Make\nthe\nweek".into());
    controls[1].caption = Some("One\ntwo".into());
    let (saved, _) = save_model(&loaded, &edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]));
    assert!(stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("Make<br>"));
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
}

/// Only the spaces and line ends of the markup join into one space. Every other space of a caption is part of its text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_legacy_caption_keeps_its_nonbreaking_spaces() {
    let captions = ["5\u{a0}kg", "5\u{202f}kg\u{3000}net", "\u{a0}\u{a0}5 kg\u{a0}\nnet\u{2003}\u{2003}weight", "\u{a0}"];
    let loaded = load(&with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", LEGACY_2007.as_bytes()));
    let sheet = first_sheet(&loaded);
    for caption in captions {
        let mut controls = loaded.model().definitions().controls(sheet).to_vec();
        for control in &mut controls[..2] {
            control.caption = Some(caption.into());
        }
        let (saved, _) = save_model(&loaded, &edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]));
        assert_eq!(load(&saved).sheets()[0].shapes().controls, controls, "{caption:?}");
    }
    let drawing = LEGACY_2007.replacen("Make the\n", "\t Make\u{a0}the \r\n ", 1);
    let loaded = load(&with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", drawing.as_bytes()));
    assert_eq!(loaded.sheets()[0].shapes().controls[0].caption.as_deref(), Some("Make\u{a0}the report"));
}

/// Excel's own markup of the captions " a  b   c" and "x  y " (16.0.20729.20116, 1 January 2027), its line ends included:
/// it is read as the captions, and written with the same nonbreaking and plain spaces.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_legacy_caption_has_the_spaces_that_excel_writes() {
    let button = "<span style='mso-spacerun:yes'>\u{a0}</span>a<span\r\n   style='mso-spacerun:yes'>\u{a0} </span>b<span style='mso-spacerun:yes'>\u{a0}\u{a0}\r\n   </span>c";
    let check = "x<span\r\n   style='mso-spacerun:yes'>\u{a0} </span>y ";
    let drawing = LEGACY_2007.replacen("Make the\n  report", button, 1).replacen("Tick", check, 1);
    let loaded = load(&with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", drawing.as_bytes()));
    let sheet = first_sheet(&loaded);
    let mut controls = loaded.model().definitions().controls(sheet).to_vec();
    assert_eq!(controls[0].caption.as_deref(), Some(" a  b   c"));
    assert_eq!(controls[1].caption.as_deref(), Some("x  y "));

    controls[0].caption = Some("  a  b   c".into());
    controls[1].caption = Some(" x  y ".into());
    let (saved, _) = save_model(&loaded, &edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.clone() }]));
    let stored = stored_text(&saved, "xl/drawings/vmlDrawing1.vml");
    let run = |spaces: &str| format!("<span style=\"mso-spacerun:yes\">{spaces}</span>");
    let (one, two, three) = (run("\u{a0}"), run("\u{a0} "), run("\u{a0}\u{a0} "));
    assert!(stored.contains(&format!("{two}a{two}b{three}c<")), "{stored}");
    assert!(stored.contains(&format!("{one}x{two}y <")), "{stored}");
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
}

/// dc-wgh7b: the first change of such a sheet states all its controls in the worksheet too, as Excel does, and removing
/// them leaves the other shapes of the legacy drawing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_wgh7b__controls_only_in_the_legacy_drawing_can_be_changed() {
    let bytes = with_part(LEGACY_CONTROLS, "xl/drawings/vmlDrawing1.vml", LEGACY_2007.as_bytes());
    let loaded = load(&bytes);
    let sheet = first_sheet(&loaded);
    let stored = loaded.model().definitions().controls(sheet).to_vec();
    let save = |controls: &[calc_doc::model::FormControl]| {
        save_model(&loaded, &edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: controls.to_vec() }])).0
    };

    let mut controls = stored.clone();
    controls[0].name = "Go".into();
    controls[0].caption = Some("Go".into());
    controls[1].checked = None;
    controls[1].hidden = false;
    controls[2].value = Some(55);
    let mut added = plain_control(1040, "CheckBox", (6, 6), (8, 7));
    added.caption = Some("New".into());
    controls.push(added);
    let saved = save(&controls);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, controls);
    // Excel 16.0.20729 opens this file and has these five controls (25 December 2026).
    assert_eq!(stored_text(&saved, "xl/worksheets/sheet1.xml").matches("<control ").count(), 5);
    assert!(stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("ObjectType=\"Pict\""));

    let saved = save(&stored[1..]);
    assert_eq!(load(&saved).sheets()[0].shapes().controls, stored[1..]);

    let saved = save(&[]);
    assert!(load(&saved).sheets()[0].shapes().controls.is_empty());
    assert!(!stored_text(&saved, "xl/worksheets/sheet1.xml").contains("<controls"));
    assert!(stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("ObjectType=\"Pict\""));

    // Alone in the legacy drawing, a removed button takes the drawing with it only when nothing else stands there.
    let loaded = load(LEGACY_CONTROLS);
    let sheet = first_sheet(&loaded);
    let (saved, _) = save_model(&loaded, &edited(&loaded, vec![WorkbookOp::SetControls { sheet, controls: Vec::new() }]));
    assert!(load(&saved).sheets()[0].shapes().controls.is_empty());
    assert!(stored_text(&saved, "xl/drawings/vmlDrawing1.vml").contains("ObjectType=\"Note\""));
}
