//! Classic's dialogs against the real workbook service: the open command, the dialog's fields
//! and keys, OK, and what the workbook holds afterwards.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::grid::Area;
use calc_skin::query::Query;
use calc_skin::{
    BorderLine, EdgeStroke, FillPattern, FormatColor, HorizontalAlignment, SourceRef, WorkbookPort, query,
};
use dna_kit::dialog::{self, Focus as DialogFocus, KeyAction, Value};
use dna_kit::commands::Reading;
use dna_kit::{Focus, KeyInput};

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

mod page;
use page::{Page, format_of};

fn enter(page: &Page, row: u32, column: u32, text: &str) {
    let at = page.at(row, column);
    page.session.select_cell(at);
    page.settle();
    page.session.begin_edit(at, Some(text.into()));
    page.session.commit_edit();
    page.settle();
}

fn select(page: &Page, first: (u32, u32), last: (u32, u32)) -> Area {
    let area = Area(page.at(first.0, first.1), page.at(last.0, last.1));
    let mut selection = page.session.selection().expect("a selection");
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![area] };
    selection.active = Some(area.0);
    page.session.select(selection);
    page.settle();
    area
}

fn key(key: &str, alt: bool, ctrl: bool) -> KeyInput {
    KeyInput { key: key.into(), ctrl, alt, shift: false, meta: false, alt_graph: false, composing: false }
}

fn set(page: &Page, id: &'static str, value: Value) {
    dialog::change(page.session, id, value);
}

/// Native-only: uses the Classic session and saves and reopens an authored workbook.
#[test]
fn zoom_dialog_sets_the_exact_scale_for_each_worksheet_view() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "7");
    enter(&page, 2, 2, "=A1*3");
    let selected = page.at(2, 2);
    let cells = query::Cells { interest: calc_skin::Interest::Area(Area(selected, selected)) };
    let calculated = || {
        let answer = page.port.ask(cells.request(), page::BUDGET).unwrap();
        let window = query::Cells::decode(answer).unwrap().body;
        let shown = &window.cells[0].shown;
        assert!(matches!(shown.provenance, calc_skin::Provenance::Calculated { .. }));
        assert_eq!(shown.value, calc_skin::RawValue::Number { bits: 21f64.to_bits() });
    };
    calculated();
    session.select_cell(selected);
    page.settle();
    let initial = session.stamp().unwrap();
    let zoom = || match session.worksheet_geometry() {
        dna_kit::Live::Ready(answer) => answer.body.zoom,
        other => panic!("Worksheet geometry was unavailable: {other:?}"),
    };
    for (command, scale) in [("grid.view-normal", 125), ("grid.view-page-layout", 140)] {
        session.command(command).unwrap();
        page.settle();
        assert_eq!(zoom(), 100);
        session.command("classic.zoom").unwrap();
        assert_eq!(dialog::open(session), Some("zoom"));
        dialog::poll(session);
        assert_eq!(dialog::state(session).unwrap().text("zoom.percent"), "100");
        set(&page, "zoom.percent", Value::Text("401".into()));
        assert!(dialog::accept(session).is_err());
        assert_eq!(dialog::open(session), Some("zoom"));
        assert_eq!(zoom(), 100);
        set(&page, "zoom.percent", Value::Text(scale.to_string()));
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(zoom(), scale);
        assert_eq!(session.active(), Some(selected));
        let current = session.stamp().unwrap();
        assert_eq!((current.model, current.calc), (initial.model, initial.calc));
        calculated();
    }

    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Custom zoom.xlsx".into(), bytes);
    page.settle();
    assert_eq!(zoom(), 140);
    session.command("grid.view-normal").unwrap();
    page.settle();
    assert_eq!(zoom(), 125);
    session.command("grid.view-page-break-preview").unwrap();
    page.settle();
    assert_eq!(zoom(), 60);
    assert_eq!(session.stamp().unwrap().model.0, 0);
}

/// Native-only: links the workbook service to drive Format Cells over the shell's packet carrier.
#[test]
fn format_cells_opens_on_the_selection_and_commits_its_changed_fields_in_one_undo_step() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "1234.5");
    enter(&page, 3, 2, "=B2*2");
    let area = select(&page, (2, 2), (3, 3));

    // Ctrl+1 opens the dialog on the selection, read from the workbook.
    assert!(page.press("Ctrl+1", Focus::Stage));
    assert_eq!(dialog::open(session), Some("format-cells"));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    let opened = dialog::state(session).unwrap();
    assert_eq!(opened.spec.tabs[opened.tab].id, "number");
    assert_eq!(opened.choice("number.category"), Some("General"));
    assert_eq!(opened.text("font.name"), "Aptos Narrow");
    assert_eq!(dna_shell::workbook::probe(session)["dialog"]["id"], "format-cells");
    assert_eq!(dna_shell::workbook::probe(session)["dialog"]["ready"], true);

    // Number: a category and its options make the code.
    set(&page, "number.category", Value::Choice(Some("Number".into())));
    set(&page, "number.separator", Value::Flag(Some(true)));
    // Ctrl+Page Down walks the tabs; access keys act on the tab shown.
    assert_eq!(dialog::key(session, &key("PageDown", false, true), DialogFocus::Frame), KeyAction::Show(1));
    assert_eq!(dialog::key(session, &key("w", true, false), DialogFocus::Frame), KeyAction::Switch("align.wrap"));
    set(&page, "align.horizontal", Value::Choice(Some("center".into())));
    dialog::show(session, "font");
    set(&page, "font.style", Value::Text("Bold".into()));
    set(&page, "font.color", Value::Choice(Some("C00000".into())));
    dialog::show(session, "border");
    assert_eq!(dialog::key(session, &key("o", true, false), DialogFocus::Frame), KeyAction::Press("border.preset-outline"));
    dialog::show(session, "fill");
    set(&page, "fill.color", Value::Choice(Some("FFFF00".into())));
    dialog::show(session, "protection");
    assert_eq!(dialog::key(session, &key("l", false, false), DialogFocus::Frame), KeyAction::Switch("protect.locked"));

    let before = session.stamp().unwrap();
    // Enter is OK.
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Frame), KeyAction::Accept);
    page.settle();
    assert_eq!(dialog::open(session), None);
    let after = session.stamp().unwrap();
    assert_eq!(after.model.0, before.model.0 + 1, "one workbook edit");

    let facts = format_of(&page, area);
    let common = facts.common;
    assert_eq!(common.number_format.as_deref(), Some("#,##0.00"));
    assert_eq!(facts.sample_text, "1234.5", "the session opens without a locale, so the grid shows General text");
    assert_eq!(common.horizontal, Some(HorizontalAlignment::Center));
    assert_eq!((common.wrap, common.bold, common.italic), (Some(true), Some(true), Some(false)));
    assert_eq!(common.font_color, Some(FormatColor::Rgb([0xC0, 0, 0])));
    let thin = EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic };
    assert_eq!((common.borders.left, common.borders.top), (Some(thin), Some(thin)));
    assert_eq!(common.borders.inside_horizontal, Some(EdgeStroke::NONE));
    assert_eq!((common.fill_color, common.pattern), (Some(FormatColor::Rgb([0xFF, 0xFF, 0])), Some(FillPattern::Solid)));
    assert_eq!(common.locked, Some(false));
    assert_eq!(page.shown(page.at(3, 2)), "2469", "the formula still calculates");

    // The dialog reopens on the tab it closed on, as Excel's does, showing what was applied.
    session.command(dna_kit::dialogs::format_cells::OPEN).unwrap();
    page.settle();
    dialog::poll(session);
    let reopened = dialog::state(session).unwrap();
    assert_eq!(reopened.spec.tabs[reopened.tab].id, "protection");
    assert_eq!(reopened.choice("number.category"), Some("Number"));
    assert_eq!(reopened.flag("number.separator"), Some(true));
    assert_eq!(reopened.text("font.style"), "Bold");
    assert_eq!(reopened.choice("border.left"), Some("thin:auto"));
    // Escape cancels and changes nothing.
    set(&page, "protect.hidden", Value::Flag(Some(true)));
    assert_eq!(dialog::key(session, &key("Escape", false, false), DialogFocus::Frame), KeyAction::Cancel);
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.stamp().unwrap().model, after.model);

    // One Undo takes the whole dialog back.
    session.command("edit.undo").unwrap();
    page.settle();
    let restored = format_of(&page, area).common;
    assert_eq!(restored.number_format.as_deref(), Some("General"));
    assert_eq!((restored.bold, restored.wrap, restored.locked), (Some(false), Some(false), Some(true)));
    assert_eq!(restored.borders.left, Some(EdgeStroke::NONE));
    assert_eq!(restored.pattern, Some(FillPattern::None));
}

/// Native-only: links the workbook service to drive Format Cells over the shell's packet carrier.
#[test]
fn format_cells_keeps_an_entry_it_cannot_accept_and_refuses_a_changed_workbook() {
    let page = Page::open();
    let session = page.session;
    let area = select(&page, (1, 1), (1, 1));
    session.command(dna_kit::dialogs::format_cells::OPEN_FONT).unwrap();
    page.settle();
    dialog::poll(session);
    let opened = dialog::state(session).unwrap();
    assert_eq!(opened.spec.tabs[opened.tab].id, "font", "Ctrl+Shift+F opens the Font tab");
    set(&page, "font.size", Value::Text("500".into()));
    assert!(dialog::accept(session).is_err());
    assert_eq!(dialog::open(session), Some("format-cells"), "the dialog stays open on a bad entry");
    assert_eq!(
        dialog::state(session).unwrap().message.as_deref(),
        Some("Font size must be between 1 and 409 points.")
    );
    set(&page, "font.size", Value::Text("14".into()));
    assert_eq!(dialog::state(session).unwrap().message, None);

    // Another writer changes the workbook under the open dialog.
    let writer = page.host.connect(calc_skin::Origin::Automation, calc_skin::WritePolicy::Commit);
    let mut other = calc_skin::Batch {
        id: "1".into(),
        workbook: None,
        base: None,
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes: vec![calc_skin::Change::Model(calc_skin::ModelChange::Enter { at: page.at(5, 5), text: "7".into(), over: false })],
    };
    other.workbook = session.stamp().map(|stamp| stamp.workbook);
    writer.commit(other).unwrap();
    page.settle();
    assert!(dialog::accept(session).is_err());
    assert_eq!(
        dialog::state(session).unwrap().message.as_deref(),
        Some("The workbook changed. Reopen Format Cells.")
    );
    assert!(dialog::close(session));
    assert_eq!(format_of(&page, area).common.font_size.as_deref(), Some("11"));
    // With nothing open, OK and the dialog keys do nothing.
    assert!(dialog::accept(session).is_err());
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Frame), KeyAction::Keep);
    assert!(dna_shell::workbook::probe(session)["dialog"].is_null());
}

fn geometry(page: &Page) -> calc_skin::WorksheetGeometry {
    geometry_on(page, page.sheet)
}

fn geometry_on(page: &Page, sheet: calc_skin::grid::Sheet) -> calc_skin::WorksheetGeometry {
    let request = query::Geometry { sheet };
    query::Geometry::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
}

fn open(page: &Page, command: &'static str) -> dna_kit::dialog::State {
    page.session.command(command).unwrap();
    page.settle();
    dialog::poll(page.session);
    assert!(dialog::is_ready(page.session), "{command} read the workbook");
    dialog::state(page.session).unwrap()
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn row_height_and_column_width_open_on_the_shared_size_and_commit_one_size() {
    let page = Page::open();
    let session = page.session;
    select(&page, (2, 2), (3, 3));
    let rows = open(&page, dna_kit::dialogs::axis_size::ROW_HEIGHT);
    assert_eq!(rows.spec.title, "Row Height");
    let default = rows.text("size").to_owned();
    assert!(default.parse::<f64>().is_ok_and(|points| points > 0.0), "the default row height: {default:?}");
    // OK without a change commits nothing.
    let before = session.stamp().unwrap();
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before.model);

    open(&page, dna_kit::dialogs::axis_size::ROW_HEIGHT);
    set(&page, "size", Value::Text("30".into()));
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Field("size")), KeyAction::Accept);
    page.settle();
    assert_eq!(geometry(&page).rows, vec![(2, Some(30.0), false), (3, Some(30.0), false)]);

    let columns = open(&page, dna_kit::dialogs::axis_size::COLUMN_WIDTH);
    assert_eq!(columns.text("size"), "8.43");
    set(&page, "size", Value::Text("300".into()));
    assert!(dialog::accept(session).is_err());
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("Column width must be between 0 and 255."));
    set(&page, "size", Value::Text("12".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert!(geometry(&page).columns.iter().any(|&(first, last, width, _)| first <= 2 && last >= 3 && width.is_some()));

    // A selection of rows with two heights opens on an empty box.
    select(&page, (1, 1), (2, 1));
    assert_eq!(open(&page, dna_kit::dialogs::axis_size::ROW_HEIGHT).text("size"), "");
    assert!(dialog::close(session));
    session.command("edit.undo").unwrap();
    page.settle();
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(geometry(&page).rows.is_empty());
}

/// Native-only: holds the shell's local workbook carrier while Row Height is applying.
#[test]
fn row_height_keeps_the_dialog_until_its_edit_is_confirmed() {
    let page = Page::open();
    let session = page.session;
    select(&page, (2, 2), (2, 2));
    open(&page, dna_kit::dialogs::axis_size::ROW_HEIGHT);
    set(&page, "size", Value::Text("45".into()));
    let before = session.stamp().unwrap().model;

    assert_eq!(
        dialog::key(session, &key("Enter", false, false), DialogFocus::Field("size")),
        KeyAction::Accept,
    );
    assert_eq!(session.stamp().unwrap().model, before);
    assert_eq!(dialog::open(session), Some("row-height"));
    assert!(!dialog::is_ready(session));
    assert!(dialog::accept(session).is_err());

    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(geometry(&page).rows, vec![(2, Some(45.0), false)]);
    assert!(session.key(&key("S", false, false), Focus::Stage));
    assert_eq!(session.edit().unwrap().text, "S");
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn insert_and_delete_ask_how_to_shift_and_act_at_once_on_whole_rows() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "1");
    enter(&page, 2, 1, "2");
    enter(&page, 1, 2, "10");
    enter(&page, 4, 3, "=A1+A2");

    // Ctrl+Shift+= on a cell opens Insert on Shift cells down.
    select(&page, (2, 1), (2, 1));
    assert!(page.press("Ctrl+Shift+=", Focus::Stage));
    dialog::poll(session);
    let insert = dialog::state(session).unwrap();
    assert_eq!((insert.spec.title, insert.choice("shift")), ("Insert", Some("down")));
    // The access key D is the option already chosen; I chooses Shift cells right.
    assert_eq!(dialog::key(session, &key("i", false, false), DialogFocus::Field("shift")), KeyAction::Choose("shift", "right".into()));
    assert_eq!(dialog::key(session, &key("d", false, false), DialogFocus::Field("shift")), KeyAction::Choose("shift", "down".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!((page.shown(page.at(2, 1)), page.shown(page.at(3, 1))), (String::new(), "2".into()));
    assert_eq!(page.shown(page.at(4, 3)), "3", "the formula follows the moved cell");

    // Ctrl+- opens Delete; Entire row removes row 2.
    assert!(page.press("Ctrl+-", Focus::Stage));
    dialog::poll(session);
    assert_eq!(dialog::state(session).unwrap().choice("shift"), Some("up"));
    set(&page, "shift", Value::Choice(Some("row".into())));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(2, 1)), "2");
    assert_eq!(page.shown(page.at(3, 3)), "3", "the formula moved up with its row");

    // Whole rows selected: no dialog, the rows are inserted at once.
    let mut selection = session.selection().unwrap();
    let rows = Area(page.at(1, 1), page.at(1, 16_384));
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![rows] };
    selection.active = Some(rows.0);
    session.select(selection);
    page.settle();
    assert!(page.press("Ctrl+Shift+=", Focus::Stage));
    assert_eq!(dialog::open(session), None);
    assert_eq!((page.shown(page.at(1, 1)), page.shown(page.at(2, 1)), page.shown(page.at(2, 2))), (String::new(), "1".into(), "10".into()));
    // Three Undos return the sheet.
    for _ in 0..3 {
        session.command("edit.undo").unwrap();
        page.settle();
    }
    assert_eq!((page.shown(page.at(1, 1)), page.shown(page.at(2, 1)), page.shown(page.at(4, 3))), ("1".into(), "2".into(), "3".into()));
}

/// Native-only: drives Home key tips against the worksheet service and its edit history.
#[test]
fn home_key_tips_insert_and_delete_entire_rows_and_columns() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 2, 5, "East");
    let before = session.stamp().unwrap().model;

    for (keys, north, east) in [
        (["h", "i", "r"], (3, 2), (3, 5)),
        (["h", "d", "r"], (2, 2), (2, 5)),
        (["h", "i", "c"], (2, 3), (2, 6)),
        (["h", "d", "c"], (2, 2), (2, 5)),
    ] {
        select(&page, (2, 2), (2, 2));
        assert!(page.press("F10", Focus::Stage));
        for key in keys {
            assert!(page.press(key, Focus::Stage));
        }
        assert_eq!(dialog::open(session), None);
        assert_eq!(page.shown(page.at(north.0, north.1)), "North");
        assert_eq!(page.shown(page.at(east.0, east.1)), "East");
    }
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 4);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 3)), "North");
    assert_eq!(page.shown(page.at(2, 6)), "East");
}

/// Native-only: drives the Clear Contents ribbon shortcut through the worksheet service.
#[test]
fn home_clear_contents_preserves_format_and_undoes_as_one_edit() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "0.4");
    enter(&page, 2, 3, "=1+2");
    enter(&page, 2, 4, "Keep");
    select(&page, (2, 2), (2, 2));
    session.command("grid.format-percentage").unwrap();
    page.settle();
    let formatted = Area(page.at(2, 2), page.at(2, 2));
    assert_eq!(format_of(&page, formatted).common.number_format.as_deref(), Some("0%"));
    select(&page, (2, 2), (2, 3));
    let before = session.stamp().unwrap().model;

    for key in ["F10", "h", "e", "c"] {
        assert!(page.press(key, Focus::Stage));
    }
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(2, 3)), "");
    assert_eq!(page.shown(page.at(2, 4)), "Keep");
    assert_eq!(format_of(&page, formatted).common.number_format.as_deref(), Some("0%"));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "0.4");
    assert_eq!(page.shown(page.at(2, 3)), "3");
}

/// Native-only: drives the Classic font shortcuts through the workbook style service.
#[test]
fn classic_font_shortcuts_toggle_authored_effects_and_undo_one_effect() {
    use calc_skin::UnderlineStyle;

    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=1+2");
    enter(&page, 2, 3, "Word");
    let selected = select(&page, (2, 2), (2, 3));
    let before = session.stamp().unwrap().model;

    for key in ["Ctrl+b", "Ctrl+i", "Ctrl+u", "Ctrl+5"] {
        assert!(page.press(key, Focus::Stage), "{key} was unhandled");
    }
    let common = format_of(&page, selected).common;
    assert_eq!((common.bold, common.italic, common.underline, common.strikethrough),
        (Some(true), Some(true), Some(UnderlineStyle::Single), Some(true)));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 4);
    assert_eq!(page.shown(page.at(2, 2)), "3");
    assert_eq!(page.shown(page.at(2, 3)), "Word");

    assert!(page.press("Ctrl+z", Focus::Stage));
    let common = format_of(&page, selected).common;
    assert_eq!((common.bold, common.italic, common.underline, common.strikethrough),
        (Some(true), Some(true), Some(UnderlineStyle::Single), Some(false)));

    for alias in ["Ctrl+2", "Ctrl+3", "Ctrl+4"] {
        assert!(page.press(alias, Focus::Stage));
    }
    let common = format_of(&page, selected).common;
    assert_eq!((common.bold, common.italic, common.underline),
        (Some(false), Some(false), Some(UnderlineStyle::None)));

    // Underline is a menu in Excel's ribbon, so its keys go one further.
    for keys in [&["F10", "h", "1"][..], &["F10", "h", "2"], &["F10", "h", "3", "u"]] {
        for key in keys {
            assert!(page.press(key, Focus::Stage));
        }
    }
    let common = format_of(&page, selected).common;
    assert_eq!((common.bold, common.italic, common.underline, common.strikethrough),
        (Some(true), Some(true), Some(UnderlineStyle::Single), Some(false)));
}

/// Native-only: reopen the real chart package with the two round 4 drawing changes.
#[test]
fn go_to_special_objects_includes_hidden_charts_and_rectangles_and_restores_the_range() {
    let source = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx");
    let part = "xl/drawings/drawing1.xml";
    let drawing = support::d1::part_text(source, part);
    let hidden = drawing.replace(r#"name="Chart 2""#, r#"name="Chart 2" hidden="1""#);
    let mixed = drawing.replace("</xdr:wsDr>", concat!(
        r#"<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff>"#,
        r#"<xdr:row>5</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="800000" cy="500000"/>"#,
        r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="8" name="Rectangle 7"/><xdr:cNvSpPr/></xdr:nvSpPr>"#,
        r#"<xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp>"#,
        r#"<xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>"#,
    ));
    let both_hidden = mixed.replace(r#"name="Chart 2""#, r#"name="Chart 2" hidden="1""#)
        .replace(r#"name="Rectangle 7""#, r#"name="Rectangle 7" hidden="1""#);
    let oval = mixed.replace("Rectangle 7", "Oval 7").replace(r#"prst="rect""#, r#"prst="ellipse""#);
    for (xml, images, shape) in [
        (&hidden, 5, None), (&mixed, 6, Some("Rectangle 7")), (&drawing, 6, None),
        (&both_hidden, 5, Some("Rectangle 7")), (&oval, 6, Some("Oval 7")),
    ] {
        let page = Page::open();
        let session = page.session;
        session.open("Objects.xlsx".into(), support::d1::replace_part(source, part, xml.as_bytes()));
        page.settle();
        let sheet = session.summary().unwrap().sheets[0].sheet;
        let query = query::Objects { sheet };
        let objects = query::Objects::decode(page.port.ask(query.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(objects.charts.len(), images);
        assert_eq!(objects.drawings.len(), usize::from(shape.is_some()));
        if let Some(name) = shape {
            let item = &objects.drawings[0];
            assert_eq!(item.name, name);
            assert_eq!(item.hidden, images == 5);
            assert_eq!(item.geometry.as_deref(), Some(if name == "Oval 7" { "ellipse" } else { "rect" }));
        }
        let at = |r, c| calc_skin::grid::Key(sheet.0, sheet.1, r, c);
        let mut names: Vec<_> = (1..=6).map(|i| format!("Chart {i}")).collect();
        if let Some(name) = shape {
            names.push(name.into());
        }
        let model = session.stamp().unwrap().model;
        for (areas, active) in [
            (vec![Area(at(3, 3), at(3, 3))], at(3, 3)),
            (vec![Area(at(2, 2), at(4, 4))], at(2, 2)),
            (vec![Area(at(1, 1), at(2, 2)), Area(at(3, 3), at(3, 3))], at(3, 3)),
        ] {
            let mut selected = session.selection().unwrap();
            selected.target = SourceRef::Cells { sheet, areas };
            selected.active = Some(active);
            session.select(selected.clone());
            page.settle();
            open(&page, dna_kit::dialogs::go_to::GO_TO_SPECIAL);
            set(&page, "special.select", Value::Choice(Some("objects".into())));
            dialog::accept(session).unwrap();
            page.settle();
            assert_eq!(session.selection().unwrap().target, SourceRef::Objects { sheet, names: names.clone() });
            assert_eq!(session.active(), Some(active));
            assert!(page.press("Escape", Focus::Stage));
            assert_eq!(session.selection().unwrap().target, selected.target);
            assert_eq!(session.active(), Some(active));
            assert_eq!(session.stamp().unwrap().model, model);
        }
    }
}

fn check_object_names(book: Vec<u8>, expected: &[&str]) {
    let page = Page::open();
    let session = page.session;
    session.open("Objects.xlsx".into(), book);
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let at = |r, c| calc_skin::grid::Key(sheet.0, sheet.1, r, c);
    let mut selected = session.selection().unwrap();
    selected.active = Some(at(2, 2));
    selected.target = SourceRef::Cells { sheet, areas: vec![Area(at(2, 2), at(4, 4))] };
    session.select(selected.clone());
    page.settle();
    let model = session.stamp().unwrap().model;
    open(&page, dna_kit::dialogs::go_to::GO_TO_SPECIAL);
    set(&page, "special.select", Value::Choice(Some("objects".into())));
    dialog::accept(session).unwrap();
    page.settle();
    let names = expected.iter().map(|name| name.to_string()).collect();
    let all = SourceRef::Objects { sheet, names };
    assert_eq!(session.selection().unwrap().target, all);
    for shortcut in ["Ctrl+Shift+ ", "Ctrl+a"] {
        let mut single = session.selection().unwrap();
        single.target = SourceRef::Object { sheet, name: expected.last().unwrap().to_string() };
        session.select(single);
        page.settle();
        assert!(page.press(shortcut, Focus::Stage));
        assert_eq!(session.selection().unwrap().target, all);
    }
    assert_eq!(session.active(), selected.active);
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, selected.target);
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: remove the unread diagram anchor from the drawing fixture before opening it.
#[test]
fn go_to_special_objects_selects_a_group_once_without_its_children() {
    let source = include_bytes!("../../../crates/calc-doc/tests/fixtures/drawing/drawing-layer.xlsx");
    let part = "xl/drawings/drawing1.xml";
    let drawing = support::d1::part_text(source, part);
    let (readable, diagram) = drawing.rsplit_once("<xdr:twoCellAnchor>").unwrap();
    assert!(diagram.contains("Diagram 8"));
    let xml = format!("{readable}</xdr:wsDr>");
    check_object_names(support::d1::replace_part(source, part, xml.as_bytes()), &[
        "Rectangle 1", "TextBox 2", "Picture 3", "Straight Arrow Connector 4", "Group 5",
    ]);
}

/// Native-only: reopen the real Forms workbook with visible and hidden linked controls.
#[test]
fn go_to_special_objects_counts_each_control_once_including_hidden_controls() {
    let source = include_bytes!("../../../crates/calc-doc/tests/fixtures/drawing/form-controls.xlsx");
    let part = "xl/drawings/vmlDrawing1.vml";
    let vml = support::d1::part_text(source, part);
    let hidden = vml.replace("z-index:2", "z-index:2;visibility:hidden");
    assert_ne!(hidden, vml);
    let names = [
        "Button 1", "Check Box 2", "Option Button 3", "Option Button 4", "List Box 5", "Scroll Bar 6",
        "Spinner 7", "Drop Down 8", "Group Box 9", "Label 10", "Option Button 11", "Option Button 12",
    ];
    check_object_names(source.to_vec(), &names);
    let book = support::d1::replace_part(source, part, hidden.as_bytes());
    check_object_names(book.clone(), &names);
    // Without the caption shapes the names can only come from the controls.
    let empty = br#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"/>"#;
    check_object_names(support::d1::replace_part(&book, "xl/drawings/drawing1.xml", empty), &names);
}

/// Native-only: drive Go To Special and selection through the real worksheet object service.
#[test]
fn go_to_special_objects_selects_the_charts_and_keeps_the_active_cell() {
    let page = Page::open();
    let session = page.session;
    let objects = || {
        session.command(dna_kit::dialogs::go_to::GO_TO_SPECIAL).unwrap();
        page.settle();
        dialog::poll(session);
        set(&page, "special.select", Value::Choice(Some("objects".into())));
        dialog::accept(session).unwrap();
        page.settle();
    };
    session.open(
        "Charts.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let at = calc_skin::grid::Key(sheet.0, sheet.1, 3, 3);
    session.select_cell(at);
    page.settle();
    let model = session.stamp().unwrap().model;
    objects();
    assert_eq!(session.mode(), dna_kit::InputMode::Object);
    assert_eq!(session.selection().unwrap().target, SourceRef::Objects {
        sheet,
        names: (1..=6).map(|i| format!("Chart {i}")).collect(),
    });
    assert_eq!(session.active(), Some(at));
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet, areas: vec![Area(at, at)] });
    assert_eq!(session.stamp().unwrap().model, model);

    // A picture mixed with shapes the grid cannot select must not give a partial selection.
    session.open(
        "Drawings.xlsx".into(),
        include_bytes!("../../../crates/calc-doc/tests/fixtures/drawing/drawing-layer.xlsx").to_vec(),
    );
    page.settle();
    let before = session.selection();
    objects();
    assert_eq!(session.selection(), before);
    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));

    // Two distinct controls with the same name cannot share a name-based selection.
    let controls = include_bytes!("../../../crates/calc-doc/tests/fixtures/drawing/form-controls.xlsx");
    let part = "xl/worksheets/sheet1.xml";
    let duplicate = support::d1::part_text(controls, part).replace("Label 10", "Button 1");
    session.open("Duplicate.xlsx".into(), support::d1::replace_part(controls, part, duplicate.as_bytes()));
    page.settle();
    let before = session.selection();
    objects();
    assert_eq!(session.selection(), before);
    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));

    session.open("Blank.xlsx".into(), calc_host::blank_package());
    page.settle();
    let before = session.selection();
    objects();
    assert_eq!(session.selection(), before);
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::Invalid { reason: "No worksheet objects".into() }));
    let alert = dialog::state(session).expect("No objects found dialog");
    assert_eq!(alert.spec.id, "no-objects");
    assert_eq!(session.notice(), "");
    assert_eq!(alert.spec.tabs[0].fields[0].label, "No objects found.");
    assert_eq!(dialog::key(session, &key("Escape", false, false), DialogFocus::Frame), KeyAction::Cancel);
    assert!(dialog::state(session).is_none());
    assert_eq!(session.selection(), before);
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn go_to_moves_the_selection_and_go_to_special_selects_the_cells_of_a_kind() {
    use dna_kit::dialog::Kind;
    use dna_kit::dialogs::go_to;
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "1");
    enter(&page, 2, 1, "=A1+1");
    enter(&page, 4, 3, "text");
    select(&page, (1, 1), (1, 1));

    // F5 opens Go To; a typed reference moves the selection and changes nothing.
    let before = session.stamp().unwrap();
    assert!(page.press("F5", Focus::Stage));
    dialog::poll(session);
    assert_eq!(dialog::state(session).unwrap().spec.title, "Go To");
    set(&page, "go-to.reference", Value::Text("C4".into()));
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Field("go-to.reference")), KeyAction::Accept);
    page.settle();
    assert_eq!(session.active(), Some(page.at(4, 3)));
    assert_eq!(session.stamp().unwrap().model, before.model);

    // Ctrl+G lists the place Go To was last used from; Special opens the second dialog.
    assert!(page.press("Ctrl+G", Focus::Stage));
    dialog::poll(session);
    let Some(Kind::List(places, _)) = dialog::state(session).unwrap().field("go-to.list").map(|field| field.kind.clone()) else {
        panic!("the Go to list");
    };
    assert_eq!(places[0].value, "$A$1");
    assert_eq!(dialog::state(session).unwrap().text("go-to.reference"), "A1");
    dialog::press(session, "go-to.special");
    page.settle();
    dialog::poll(session);
    assert_eq!(dialog::open(session), Some("go-to-special"));
    assert_eq!(dialog::state(session).unwrap().choice("special.select"), Some("notes"));
    // Access keys: O is Constants, F is Formulas.
    assert_eq!(
        dialog::key(session, &key("f", true, false), DialogFocus::Frame),
        KeyAction::Choose("special.select", "formulas".into())
    );
    dialog::accept(session).unwrap();
    page.settle();
    let selection = session.selection().unwrap();
    assert_eq!(selection.target, SourceRef::Cells { sheet: page.sheet, areas: vec![Area(page.at(2, 1), page.at(2, 1))] });
    assert_eq!(selection.active, Some(page.at(2, 1)));

    // Constants on the sheet, text only.
    session.command(go_to::GO_TO_SPECIAL).unwrap();
    page.settle();
    dialog::poll(session);
    set(&page, "special.select", Value::Choice(Some("constants".into())));
    set(&page, "special.numbers", Value::Flag(Some(false)));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(
        session.selection().unwrap().target,
        SourceRef::Cells { sheet: page.sheet, areas: vec![Area(page.at(4, 3), page.at(4, 3))] }
    );

    // Nothing of the kind: Excel's alert text, and the selection stays.
    session.command(go_to::GO_TO_SPECIAL).unwrap();
    page.settle();
    dialog::poll(session);
    dialog::accept(session).unwrap();
    page.settle();
    assert!(session.notice().contains("No cells were found."), "{}", session.notice());
    assert_eq!(session.active(), Some(page.at(4, 3)));
    assert_eq!(session.stamp().unwrap().model, before.model, "Go To edits nothing");
}

/// Native-only: hold the Classic packet carrier while the modeless dialog's target changes.
#[test]
fn find_and_replace_ignore_a_late_answer_after_the_user_moves() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "hit");
    enter(&page, 1, 2, "hit");
    select(&page, (1, 1), (1, 1));
    open(&page, dna_kit::dialogs::find_replace::REPLACE);
    set(&page, "find.what", Value::Text("hit".into()));
    set(&page, "find.replace-with", Value::Text("changed".into()));
    let before = session.stamp().unwrap().model;
    for replace in [false, true] {
        select(&page, (1, 1), (1, 1));
        if replace {
            dialog::press(session, "find.replace-one");
        } else {
            dialog::accept(session).unwrap();
        }
        session.select_cell(page.at(3, 3));
        page.settle();
        assert_eq!(session.active(), Some(page.at(3, 3)));
        assert_eq!(session.stamp().unwrap().model, before);
        assert_eq!(page.shown(page.at(1, 1)), "hit");
        assert_eq!(page.shown(page.at(1, 2)), "hit");
    }
    // With no further selection change, Replace first finds A1, then rewrites it.
    dialog::press(session, "find.replace-one");
    page.settle();
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.stamp().unwrap().model, before);
    dialog::press(session, "find.replace-one");
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "changed");
    assert_eq!(session.active(), Some(page.at(1, 2)));
}

/// Native-only: reopen the bar while the previous Find All packet is still in flight.
#[test]
fn find_all_does_not_publish_an_old_page_in_a_new_dialog() {
    use dna_kit::dialogs::find_replace;
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "hit");
    select(&page, (1, 1), (1, 1));
    open(&page, find_replace::FIND);
    set(&page, "find.what", Value::Text("hit".into()));
    dialog::press(session, "find.all");
    assert!(dialog::close(session));
    let bar = open(&page, find_replace::REPLACE);
    assert_eq!(bar.message, None);
    set(&page, "find.what", Value::Text("hit".into()));
    dialog::press(session, "find.all");
    page.settle();
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("1 cell(s) found"));
}

/// Native-only: repeats Find through the Classic shell after the docked bar has closed.
#[test]
fn shift_f4_repeats_the_last_find_with_its_options() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "Total");
    enter(&page, 2, 2, "total");
    enter(&page, 3, 3, "Total");
    enter(&page, 5, 1, "Total");
    select(&page, (1, 1), (1, 1));
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+F", Focus::Stage));
    dialog::poll(session);
    set(&page, "find.what", Value::Text("Total".into()));
    set(&page, "find.match-case", Value::Flag(Some(true)));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.active(), Some(page.at(3, 3)));
    assert!(dialog::close(session));
    select(&page, (1, 1), (1, 1));

    for (row, column) in [(3, 3), (5, 1), (1, 1)] {
        assert!(page.press("Shift+F4", Focus::Stage));
        assert_eq!(session.active(), Some(page.at(row, column)));
        assert_eq!(dialog::open(session), None);
    }
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn a_search_of_the_workbook_goes_on_from_the_worksheet_it_came_to() {
    use dna_kit::dialogs::find_replace;
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "north budget");
    session.command("grid.new-worksheet").unwrap();
    page.settle();
    let first = session.active().expect("the new worksheet's active cell");
    assert_ne!(session.active_sheet(), Some(page.sheet), "the new worksheet is shown");
    let south = calc_skin::grid::Key(first.0, first.1, 3, 2);
    session.select_cell(south);
    page.settle();
    session.begin_edit(south, Some("south budget".into()));
    session.commit_edit();
    page.settle();

    open(&page, find_replace::FIND);
    set(&page, "find.within", Value::Choice(Some("workbook".into())));
    set(&page, "find.what", Value::Text("budget".into()));
    for at in [page.at(1, 1), south, page.at(1, 1)] {
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(session.active(), Some(at), "{:?}", dialog::state(session).unwrap().message);
    }
    // Shift+F4 repeats it without the bar.
    assert!(dialog::close(session));
    assert!(page.press("Shift+F4", Focus::Stage));
    page.settle();
    assert_eq!(session.active(), Some(south));
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn find_walks_the_matches_and_replace_all_changes_them_at_once() {
    use dna_kit::dialogs::find_replace;
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "total");
    enter(&page, 3, 2, "subtotal");
    enter(&page, 5, 1, "Total");
    select(&page, (1, 1), (1, 1));

    // Ctrl+F opens the bar. It is not modal: the dialog stays open across Find Next.
    assert!(page.press("Ctrl+F", Focus::Stage));
    dialog::poll(session);
    let bar = dialog::state(session).unwrap();
    assert_eq!((bar.spec.title, bar.spec.accept), ("Find and Replace", "Find Next"));
    // Find Next with nothing to find says so.
    dialog::accept(session).unwrap();
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("Enter what to find."));
    set(&page, "find.what", Value::Text("total".into()));
    // Enter is Find Next: from A1 to B3, to A5, and round to A1.
    for (row, column) in [(3, 2), (5, 1), (1, 1)] {
        assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Field("find.what")), KeyAction::Accept);
        page.settle();
        assert_eq!(session.active(), Some(page.at(row, column)));
        assert_eq!(dialog::open(session), Some("find"), "the bar stays open");
    }
    // Match case narrows it to one.
    set(&page, "find.match-case", Value::Flag(Some(true)));
    set(&page, "find.what", Value::Text("Total".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.active(), Some(page.at(5, 1)));
    set(&page, "find.what", Value::Text("absent".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some(find_replace::NOT_FOUND));
    // Find All counts the matches.
    set(&page, "find.match-case", Value::Flag(Some(false)));
    set(&page, "find.what", Value::Text("total".into()));
    dialog::press(session, "find.all");
    page.settle();
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("3 cell(s) found"));
    assert!(dialog::close(session));

    // Ctrl+H adds the replace fields. Replace changes the active match and moves on.
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+H", Focus::Stage));
    dialog::poll(session);
    set(&page, "find.what", Value::Text("total".into()));
    set(&page, "find.replace-with", Value::Text("sum".into()));
    dialog::press(session, "find.replace-one");
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "sum");
    assert_eq!(session.active(), Some(page.at(3, 2)));
    // Replace All changes them at once, as Excel does, and says how many.
    dialog::press(session, "find.replace-all");
    page.settle();
    assert_eq!((page.shown(page.at(3, 2)), page.shown(page.at(5, 1))), ("subsum".into(), "sum".into()));
    // One Undo takes Replace All back; another takes Replace back.
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!((page.shown(page.at(3, 2)), page.shown(page.at(1, 1))), ("subtotal".into(), "sum".into()));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "total");
}

/// Native-only: links the Classic Replace dialog to the real workbook service.
#[test]
fn replace_all_wildcards_rewrites_the_excel_match_spans_in_one_edit() {
    let page = Page::open();
    let session = page.session;
    for (column, entry) in [(1, "axbxc"), (2, "axb"), (3, "x1y2z"), (4, "abcabc")] {
        enter(&page, 1, column, entry);
    }
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+H", Focus::Stage));
    dialog::poll(session);
    set(&page, "find.replace-with", Value::Text("[R]".into()));
    let values = || [1, 2, 3, 4].map(|column| page.shown(page.at(1, column)));
    let original = ["axbxc", "axb", "x1y2z", "abcabc"];

    // Excel 16.0.20625 Range.Replace, ww36/s2xup: the inner star stops at the
    // first closing literal, while a question mark replaces one character.
    for (pattern, whole, expected) in [
        ("a*b", false, ["[R]xc", "[R]", "x1y2z", "[R]c[R]c"]),
        ("a*b", true, ["axbxc", "[R]", "x1y2z", "abcabc"]),
        ("?", false, ["[R][R][R][R][R]", "[R][R][R]", "[R][R][R][R][R]", "[R][R][R][R][R][R]"]),
    ] {
        set(&page, "find.what", Value::Text(pattern.into()));
        set(&page, "find.entire", Value::Flag(Some(whole)));
        let before = session.stamp().unwrap().model;
        dialog::press(session, "find.replace-all");
        page.settle();
        assert_eq!(values(), expected, "{}", session.notice());
        assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
        session.command("edit.undo").unwrap();
        page.settle();
        assert_eq!(values(), original);
    }

    assert!(dialog::close(session));
    enter(&page, 2, 1, "abab");
    select(&page, (2, 1), (2, 2));
    assert!(page.press("Ctrl+H", Focus::Stage));
    dialog::poll(session);
    set(&page, "find.what", Value::Text("a*".into()));
    set(&page, "find.replace-with", Value::Text("[R]".into()));
    set(&page, "find.entire", Value::Flag(Some(false)));
    dialog::press(session, "find.replace-all");
    page.settle();
    assert_eq!(page.shown(page.at(2, 1)), "[R]", "a trailing star takes the remaining text");
    assert_eq!(values(), original);
}

/// Native-only: drives Classic's Print Area key tips and session history on a multiple selection.
#[test]
fn page_setup_sets_and_clears_the_selected_print_areas_as_single_edits() {
    let page = Page::open();
    let session = page.session;
    let first = select(&page, (2, 2), (5, 3));
    let second = Area(page.at(7, 5), page.at(8, 6));
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![first, second] };
    session.select(selection);
    page.settle();
    let area = || {
        let request = query::PageSetupOf { sheet: page.sheet };
        let answer = page.port.ask(request.request(), page::BUDGET).unwrap();
        query::PageSetupOf::decode(answer).unwrap().body.print_area
    };
    let before = session.stamp().unwrap().model;
    key_tip(&page, &["p", "r", "s"]);
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(area().as_deref(), Some("$B$2:$C$5,$E$7:$F$8"));
    key_tip(&page, &["p", "r", "c"]);
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 2);
    assert_eq!(area().as_deref(), Some(""));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(area().as_deref(), Some("$B$2:$C$5,$E$7:$F$8"));
}

/// Native-only: drives the Classic Breaks menu through the shell, history and print projection.
#[test]
fn page_setup_break_commands_use_the_selection_and_preserve_unrelated_lines() {
    let page = Page::open();
    let session = page.session;
    let print = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let breaks = |command| {
        key_tip(&page, &["p", "b", command]);
        page.settle();
    };
    select(&page, (1, 1), (12, 6));
    key_tip(&page, &["p", "r", "s"]);
    page.settle();
    let before = session.stamp().unwrap().model;
    select(&page, (5, 1), (5, 16_384));
    breaks("i");
    let rows = print();
    assert_eq!(rows.plan.pages.len(), 2);
    assert_eq!(rows.plan.breaks.rows, [(5, true)]);
    assert!(rows.plan.breaks.columns.is_empty());
    assert_eq!(rows.settings.row_breaks[0].max, 5);
    select(&page, (1, 3), (1_048_576, 3));
    breaks("i");
    assert_eq!(print().plan.pages.len(), 4);
    select(&page, (9, 5), (9, 5));
    breaks("i");
    let both = print();
    assert_eq!(both.plan.pages.len(), 9);
    assert_eq!(both.plan.breaks.rows, [(5, true), (9, true)]);
    assert_eq!(both.plan.breaks.columns, [(3, true), (5, true)]);
    assert_eq!(both.settings.column_breaks[1].max, 11);
    breaks("i");
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 3);
    breaks("r");
    let removed = print();
    assert_eq!(removed.plan.pages.len(), 4);
    assert_eq!(removed.plan.breaks.rows, [(5, true)]);
    assert_eq!(removed.plan.breaks.columns, [(3, true)]);
    breaks("a");
    assert_eq!(print().plan.pages.len(), 1);
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 5);
    for expected in [removed, both] {
        session.command("edit.undo").unwrap();
        page.settle();
        assert_eq!(print().plan, expected.plan);
    }
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(print().plan.pages.len(), 4);
}

/// Native-only: uses the Classic shell to submit a print area and manual breaks in one dialog edit.
#[test]
fn page_setup_scopes_manual_breaks_to_the_print_area_that_starts_at_column_a() {
    // wh1 Windows Excel, build 20625. A20 cuts the first range only, A50 the second.
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:D40,F1:J60".into()));
    set(&page, "breaks.rows", Value::Text("20,50".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let print = preview();
    let stored = &print.settings.row_breaks;
    assert_eq!(stored.iter().map(|b| (b.id, b.min, b.max)).collect::<Vec<_>>(), [(19, 0, 3), (49, 0, 16_383)]);
    let manual: Vec<_> = print.plan.pages.iter().filter(|p| p.manual_bottom).map(|p| p.body.1).collect();
    assert_eq!(manual, [page.at(19, 4), page.at(49, 10)]);
    session.command("grid.view-page-break-preview").unwrap();
    page.settle();
    let breaks = geometry(&page).page_breaks.unwrap();
    assert!(breaks.columns.is_empty(), "the gap before F is not a column break");
    assert_eq!(breaks.rows.iter().copied().filter(|b| b.1).collect::<Vec<_>>(), [(20, true), (50, true)]);
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(geometry(&page).page_bodies.is_empty());
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(preview().plan, print.plan);
}

/// Native-only: drives the preview and Page Setup through the shell's packet carrier.
#[test]
fn page_setup_preview_scaling_replans_and_undo_restores_manual_breaks() {
    use calc_skin::PageScaling;
    use dna_grid::printing::{cancel, set_scaling};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:R60".into()));
    set(&page, "breaks.rows", Value::Text("31".into()));
    set(&page, "breaks.columns", Value::Text("10".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let plan = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan
    };
    let original = plan();
    assert_eq!(original.breaks.rows, [(31, true)]);
    assert_eq!(original.breaks.columns, [(10, true)]);
    assert!(set_scaling(session, "sheet").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let initial = session.stamp().unwrap().model;
    set_scaling(session, "none").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, initial, "already at 100%");
    for (id, scaling, pages) in [
        ("rows", PageScaling::FitTo { wide: None, tall: Some(1) }, 2),
        ("columns", PageScaling::FitTo { wide: Some(1), tall: None }, 1),
        ("sheet", PageScaling::FitTo { wide: Some(1), tall: Some(1) }, 1),
        ("none", PageScaling::AdjustTo(100), 4),
    ] {
        let before = session.stamp().unwrap().model;
        set_scaling(session, id).unwrap_or_else(|error| panic!("{id} {error} {}", session.notice()));
        page.settle();
        assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
        let request = query::PageSetupOf { sheet: page.sheet };
        let settings = query::PageSetupOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(settings.scaling, Some(scaling));
        assert_eq!(plan().pages.len(), pages, "{id}");
    }
    assert!(cancel(session));
    assert_eq!(plan(), original);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan().pages.len(), 1);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), original);
}

/// Native-only: uses the shell carrier to compare the live grid with the host's print document.
#[test]
fn page_setup_manual_breaks_and_page_specific_headings_share_the_preview_plan() {
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for flag in ["hf.first", "hf.odd-even"] {
        set(&page, flag, Value::Flag(Some(true)));
    }
    for (id, value) in [
        ("page.first", "4"),
        ("header.center", "Normal &P"),
        ("first-header.left", "Cover"),
        ("even-footer.right", "Even &P"),
        ("sheet.area", "B2:E10"),
        ("breaks.rows", "6"),
        ("breaks.columns", "4"),
    ] {
        set(&page, id, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let print = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let preview = print();
    let pages = &preview.plan.pages;
    assert_eq!(pages.len(), 4);
    assert_eq!(pages[0].number, 4);
    assert_eq!(pages[0].body, Area(page.at(2, 2), page.at(5, 3)));
    assert_eq!(pages[3].body, Area(page.at(6, 4), page.at(10, 5)));
    let heading = |index: usize, footer| calc_skin::print::page_header(
        &preview.settings, index, pages[index].number, footer,
    );
    assert_eq!(heading(0, false), "&LCover");
    assert_eq!(heading(1, true), "&REven &P");
    assert_eq!(heading(2, false), "&CNormal &P");
    session.command("grid.view-page-break-preview").unwrap();
    page.settle();
    let breaks = geometry(&page).page_breaks.unwrap();
    assert_eq!(breaks.rows, vec![(6, true)]);
    assert_eq!(breaks.columns, vec![(4, true)]);
    session.command("grid.view-page-layout").unwrap();
    page.settle();
    assert_eq!(geometry(&page).page_bodies, pages.iter().map(|p| p.body).collect::<Vec<_>>());
    let again = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(again.text("even-footer.right"), "Even &P");
    assert_eq!(again.text("breaks.columns"), "4");
    set(&page, "breaks.rows", Value::Text(String::new()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(print().plan.pages.len(), 2);
    assert_eq!(geometry(&page).page_bodies.len(), 2);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(print().plan, preview.plan);
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn page_setup_opens_on_the_sheets_settings_and_commits_the_changed_ones_in_one_edit() {
    use calc_skin::{PageMargins, PageOrientation, PageScaling};
    let page = Page::open();
    let session = page.session;
    let read = || {
        let request = query::PageSetupOf { sheet: page.sheet };
        query::PageSetupOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.spec.tabs.iter().map(|tab| tab.id).collect::<Vec<_>>(), ["page", "margins", "header-footer", "sheet"]);
    assert_eq!((opened.choice("page.orientation"), opened.text("page.percent")), (Some("portrait"), "100"));
    // Access keys on the Page tab; Ctrl+Page Down to Margins.
    assert_eq!(
        dialog::key(session, &key("l", true, false), DialogFocus::Frame),
        KeyAction::Choose("page.orientation", "landscape".into())
    );
    assert_eq!(dialog::key(session, &key("f", true, false), DialogFocus::Frame), KeyAction::Choose("page.scaling", "fit".into()));
    set(&page, "page.tall", Value::Text(String::new()));
    assert_eq!(dialog::key(session, &key("PageDown", false, true), DialogFocus::Frame), KeyAction::Show(1));
    set(&page, "margins.top", Value::Text("1".into()));
    dialog::show(session, "header-footer");
    set(&page, "header.center", Value::Text("Budget &A".into()));
    dialog::show(session, "sheet");
    set(&page, "sheet.area", Value::Text("A1:C10".into()));
    set(&page, "sheet.rows", Value::Text("$1:$1".into()));
    assert_eq!(dialog::key(session, &key("g", true, false), DialogFocus::Frame), KeyAction::Switch("sheet.gridlines"));
    let before = session.stamp().unwrap();
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.model.0 + 1, "one workbook edit");
    let set_up = read();
    assert_eq!(set_up.orientation, Some(PageOrientation::Landscape));
    assert_eq!(set_up.scaling, Some(PageScaling::FitTo { wide: Some(1), tall: None }));
    assert_eq!(set_up.margins, Some(PageMargins { top: 1.0, ..PageMargins::NORMAL }));
    assert_eq!(set_up.header.as_deref(), Some("&CBudget &A"));
    assert_eq!((set_up.print_area.as_deref(), set_up.print_titles.as_deref()), (Some("$A$1:$C$10"), Some("$1:$1")));
    assert_eq!(set_up.gridlines, Some(true));
    let request = query::PrintPreviewOf { sheet: page.sheet };
    let preview = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
    assert_eq!(preview.plan.pages.len(), 1);
    assert!(preview.plan.paper_width > preview.plan.paper_height);
    assert_eq!(preview.plan.margins[2], 96.);
    assert_eq!(preview.plan.pages[0].body.1, page.at(10, 3));
    assert!(preview.settings.print_gridlines());
    assert_eq!(preview.settings.headers["oddHeader"], "&CBudget &A");
    assert!(page.press("Ctrl+P", Focus::Stage));
    page.settle();
    assert!(dna_grid::printing::cancel(session));
    assert_eq!(session.stamp().unwrap().model.0, before.model.0 + 1);
    // The dialog reopens on the Sheet tab with what was applied.
    let again = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(again.spec.tabs[again.tab].id, "sheet");
    assert_eq!((again.text("sheet.area"), again.text("sheet.rows"), again.text("header.center")), ("$A$1:$C$10", "$1:$1", "Budget &A"));
    assert_eq!((again.choice("page.scaling"), again.text("page.wide"), again.text("page.tall")), (Some("fit"), "1", ""));
    // A margin that is no number keeps the dialog open with the reason.
    set(&page, "margins.left", Value::Text("wide".into()));
    assert!(dialog::accept(session).is_err());
    assert_eq!(
        dialog::state(session).unwrap().message.as_deref(),
        Some("Enter each margin as a number of inches from 0 to 100.")
    );
    assert!(dialog::close(session));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(read().orientation, Some(PageOrientation::Portrait));
    assert_eq!(read().print_area.as_deref(), Some(""));
}

/// Native-only: links the workbook service to drive the dialogs over the shell's packet carrier.
#[test]
fn data_validation_sets_a_whole_rule_from_three_tabs_and_clear_all_removes_it() {
    use calc_skin::{ValidationAlert, ValidationAllow, ValidationRule};
    use dna_kit::dialogs::data_validation;
    let page = Page::open();
    let session = page.session;
    let area = select(&page, (2, 2), (4, 2));
    let read = || {
        let request = query::ValidationRuleFor { selected: area };
        query::ValidationRuleFor::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let opened = open(&page, data_validation::OPEN);
    assert_eq!(opened.spec.tabs.iter().map(|tab| tab.label).collect::<Vec<_>>(), ["Settings", "Input Message", "Error Alert"]);
    assert_eq!(opened.choice("dv.allow"), Some("any"));
    set(&page, "dv.allow", Value::Choice(Some("whole".into())));
    // OK without limits keeps the dialog open with Excel's text.
    assert!(dialog::accept(session).is_err());
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("You must enter both a Maximum and Minimum."));
    set(&page, "dv.minimum", Value::Text("1".into()));
    set(&page, "dv.maximum", Value::Text("10".into()));
    assert_eq!(dialog::key(session, &key("PageDown", false, true), DialogFocus::Frame), KeyAction::Show(1));
    set(&page, "dv.input-title", Value::Text("Quantity".into()));
    dialog::show(session, "error-alert");
    set(&page, "dv.style", Value::Choice(Some("warning".into())));
    set(&page, "dv.error-message", Value::Text("Check the quantity.".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(read(), ValidationRule {
        allow: ValidationAllow::WholeNumber,
        first: "1".into(),
        second: "10".into(),
        input_title: "Quantity".into(),
        error_style: ValidationAlert::Warning,
        error_message: "Check the quantity.".into(),
        ..ValidationRule::default()
    });
    // Reopened, the rule is in its boxes; Clear All and OK remove it in one edit.
    let again = open(&page, data_validation::OPEN);
    assert_eq!((again.choice("dv.allow"), again.text("dv.minimum"), again.text("dv.maximum")), (Some("whole"), "1", "10"));
    assert_eq!((again.choice("dv.style"), again.text("dv.input-title")), (Some("warning"), "Quantity"));
    dialog::show(session, "settings");
    assert_eq!(dialog::key(session, &key("c", true, false), DialogFocus::Frame), KeyAction::Press("dv.clear"));
    assert_eq!(dialog::state(session).unwrap().choice("dv.allow"), Some("any"));
    assert_eq!(dialog::open(session), Some("data-validation"), "Clear All leaves the dialog open");
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(read(), ValidationRule::default());
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(read().allow, ValidationAllow::WholeNumber);
    // Several selected areas get Excel's refusal instead of a dialog.
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![area, Area(page.at(8, 8), page.at(8, 8))] };
    session.select(selection);
    page.settle();
    assert!(session.command(data_validation::OPEN).is_err());
    assert_eq!(dialog::open(session), None);
}

/// Native-only: links both Conditional Formatting families to the workbook service and its Undo history.
#[test]
fn conditional_formatting_authors_and_lists_a_formula_rule_in_the_shared_frame() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "8");
    enter(&page, 3, 2, "3");
    let area = select(&page, (2, 2), (3, 2));
    let before = session.stamp().unwrap().model;

    for key in ["F10", "h", "l", "r"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(dialog::open(session), Some("conditional-rules-manager"));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    assert!(dialog::close(session));
    assert_eq!(session.stamp().unwrap().model, before);

    for key in ["F10", "h", "l", "n"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(dialog::open(session), Some("conditional-new-rule"));
    set(&page, "conditional.formula", Value::Text("=B2>5".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    page.host.with_session(calc_skin::SelectionCause::History, |book| {
        let rules = book.host().model().definitions().conditional_rules(page.sheet.id());
        let [source] = rules else { panic!("expected one rule") };
        let rule = calc_host::conditional_rule(source).unwrap();
        assert_eq!(rule.kind, "expression");
        assert_eq!(rule.formulas, ["B2>5"]);
        assert_eq!(source.areas, [area.area().unwrap()]);
    });

    assert!(page.press("Ctrl+z", Focus::Stage));
    page.host.with_session(calc_skin::SelectionCause::History, |book| {
        assert!(book.host().model().definitions().conditional_rules(page.sheet.id()).is_empty());
    });
}

/// Native-only: tests the Rules Manager, the typed workbook carrier and two Undo steps.
#[test]
fn rules_manager_uses_source_indices_after_the_display_order_changes() {
    let page = Page::open();
    let session = page.session;
    // Each new rule goes on top and keeps its place in the file, so "=1=1" is source 2.
    for formula in ["=3=3", "=2=2", "=1=1"] {
        session.command("classic.conditional-new-rule").unwrap();
        set(&page, "conditional.formula", Value::Text(formula.into()));
        dialog::accept(session).unwrap();
        page.settle();
    }
    let read = || {
        let request = query::ConditionalRulesOf { sheet: page.sheet };
        query::ConditionalRulesOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap())
            .unwrap().body.into_iter().map(|rule| rule.formulas[0].clone()).collect::<Vec<_>>()
    };
    let open_manager = || {
        session.command("classic.conditional-rules-manager").unwrap();
        page.settle();
        dialog::poll(session);
        assert!(dialog::is_ready(session));
    };
    open_manager();
    set(&page, "conditional.rules", Value::Choice(Some("1".into())));
    dialog::press(session, "conditional.move-up");
    assert_eq!(read(), ["1=1", "2=2", "3=3"]);
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(read(), ["2=2", "1=1", "3=3"]);

    open_manager();
    set(&page, "conditional.rules", Value::Choice(Some("2".into())));
    dialog::press(session, "conditional.delete-rule");
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(read(), ["2=2", "3=3"]);
    for expected in [["2=2", "1=1", "3=3"], ["1=1", "2=2", "3=3"]] {
        session.command("edit.undo").unwrap();
        page.settle();
        assert_eq!(read(), expected);
    }
}

/// Native-only: tests editing a rule through the dialog and the workbook's revision history.
#[test]
fn edit_formatting_rule_changes_the_applied_range_and_keeps_its_format() {
    let page = Page::open();
    let session = page.session;
    session.command("classic.conditional-new-rule").unwrap();
    set(&page, "conditional.formula", Value::Text("=A1>5".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let read = || page.host.with_session(calc_skin::SelectionCause::History, |book| {
        let rules = book.host().model().definitions().conditional_rules(page.sheet.id());
        let [source] = rules else { panic!("expected one rule") };
        (source.clone(), calc_host::conditional_rule(source).unwrap().dxf)
    });
    let (original, dxf) = read();
    session.command("classic.conditional-rules-manager").unwrap();
    page.settle();
    dialog::poll(session);
    set(&page, "conditional.rules", Value::Choice(Some("0".into())));
    dialog::press(session, "conditional.edit-rule");
    assert_eq!(dialog::open(session), Some("conditional-edit-rule"));
    assert_eq!(dialog::state(session).unwrap().text("conditional.formula"), "=A1>5");

    set(&page, "conditional.formula", Value::Text("=B2<5".into()));
    set(&page, "conditional.applies-to", Value::Text("=B2:B3".into()));
    set(&page, "conditional.stop-if-true", Value::Flag(Some(true)));
    dialog::accept(session).unwrap();
    page.settle();
    let (edited, after_dxf) = read();
    assert_eq!(edited.areas, [Area(page.at(2, 2), page.at(3, 2)).area().unwrap()]);
    assert_eq!(edited.formulas, ["B2<5"]);
    assert!(edited.stop);
    assert_eq!(after_dxf, dxf);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(read().0, original);
}

/// Native-only: drives the same Paste Name dialog and the authored workbook as Classic.
#[test]
fn paste_name_inserts_the_chosen_name_without_committing_the_draft() {
    use calc_skin::{Batch, Change, ModelChange, NameChange, NameScope};
    use dna_kit::InputMode;

    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "3");
    let base = session.stamp().unwrap();
    session.submit(Batch {
        id: String::new(),
        workbook: Some(base.workbook),
        base: Some(base.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Define Name".into()),
        changes: vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "RevenueBase".into(), formula: "=Sheet1!$B$2".into(), comment: None },
        })],
    });
    page.settle();
    let model = session.stamp().unwrap().model;
    assert_eq!(model.0, base.model.0 + 1);
    let at = page.at(2, 6);
    session.select_cell(at);
    page.settle();
    assert!(page.press("F2", Focus::Stage));
    session.edit_text("=SUM(".into());
    assert!(page.press("F3", Focus::Editor));
    assert_eq!(dialog::open(session), Some("paste-name"));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    assert_eq!(session.edit().unwrap().text, "=SUM(");
    set(&page, "paste-name.name", Value::Choice(Some("RevenueBase".into())));
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Frame), KeyAction::Accept);
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.edit().unwrap().text, "=SUM(RevenueBase");
    assert_eq!(session.mode(), InputMode::Edit);
    assert_eq!(session.active(), Some(at));
    assert_eq!(session.stamp().unwrap().model, model);
    session.edit_text("=SUM(RevenueBase)".into());
    assert!(page.press("Enter", Focus::Editor));
    assert_eq!(page.shown(at), "3");
    assert_eq!(session.stamp().unwrap().model.0, model.0 + 1);
}

/// Native-only: drives Paste List through the workbook and one undo record.
#[test]
fn paste_name_list_authors_names_and_refers_to_text_in_one_edit() {
    use calc_skin::{Batch, Change, ModelChange, NameChange, NameScope};

    let page = Page::open();
    let session = page.session;
    let start = session.stamp().unwrap();
    session.submit(Batch {
        id: String::new(),
        workbook: Some(start.workbook),
        base: Some(start.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Define Names".into()),
        changes: [("TaxRate", "=5"), ("RevenueBase", "=Sheet1!$B$2")].into_iter()
            .map(|(name, formula)| Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
            })).collect(),
    });
    page.settle();
    let base = session.stamp().unwrap().model;
    assert_eq!(base.0, start.model.0 + 1);
    let at = page.at(2, 6);
    session.select_cell(at);
    page.settle();
    assert!(page.press("F3", Focus::Stage));
    assert_eq!(dialog::open(session), Some("paste-name"));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    assert_eq!(session.stamp().unwrap().model, base);
    assert!(dialog::accept(session).is_err(), "OK requires an explicit Paste List action in Ready");
    page.settle();
    assert_eq!(dialog::open(session), Some("paste-name"));
    assert_eq!(session.stamp().unwrap().model, base);
    dialog::press(session, "paste-name.list");
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 1);
    assert_eq!(session.active(), Some(at));
    let entries = [
        (page.at(2, 6), "RevenueBase"), (page.at(2, 7), "=Sheet1!$B$2"),
        (page.at(3, 6), "TaxRate"), (page.at(3, 7), "=5"),
    ];
    page.host.with_session(calc_skin::SelectionCause::History, |book| {
        for (at, expected) in entries {
            let Some(calc_host::CellInput::Text(text)) = book.host().model().cell(at.cell().unwrap()) else {
                panic!("Paste List entry is literal text: {at:?}");
            };
            assert_eq!(text.text().to_string_lossy(), expected);
        }
    });
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 2);
    for (at, _) in entries {
        assert!(page.shown(at).is_empty());
    }
}

/// Native-only: exercises the Classic dialog, review, and authored worksheet name table.
#[test]
fn create_names_from_the_top_row_reviews_one_batch_and_undoes_both_names() {
    use calc_skin::{InventoryItem, InventoryKind, ModelPropertyDiff, NameScope};
    use dna_kit::{Live, Seam};

    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 2, "Revenue");
    enter(&page, 1, 3, "Units");
    let selected = select(&page, (1, 2), (3, 3));
    let base = session.stamp().unwrap().model;
    let inventory = session.watch(query::Inventory {
        kinds: vec![InventoryKind::Names],
    });
    page.settle();
    let names = || {
        let Live::Ready(answer) = session.read(inventory) else {
            panic!("the names arrived")
        };
        answer
            .body
            .into_iter()
            .filter_map(|item| match item {
                InventoryItem::Name {
                    name,
                    formula,
                    scope: NameScope::Workbook,
                    hidden: false,
                    ..
                } if ["Revenue", "Units"].contains(&name.as_str()) => Some((name, formula)),
                _ => None,
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    assert!(names().is_empty());
    assert!(page.press("Ctrl+Shift+F3", Focus::Stage));
    assert_eq!(dialog::open(session), Some("create-names"));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    assert_eq!(
        dialog::state(session).unwrap().flag("create-names.top"),
        Some(true)
    );
    assert_eq!(
        dialog::key(session, &key("Enter", false, false), DialogFocus::Frame),
        KeyAction::Accept
    );
    page.settle();
    let Seam::Review(preview) = session.seam() else {
        panic!("review the proposed names")
    };
    assert!(preview.writes.is_empty());
    let proposed: std::collections::BTreeMap<_, _> = preview
        .properties
        .into_iter()
        .map(|diff| match diff {
            ModelPropertyDiff::DefinedName {
                scope: NameScope::Workbook,
                before: None,
                after: Some(name),
            } => (name.name, name.formula),
            property => panic!("unexpected property {property:?}"),
        })
        .collect();
    assert_eq!(proposed.len(), 2);
    assert_eq!(session.stamp().unwrap().model, base);
    assert!(names().is_empty());
    session.apply_review();
    page.settle();
    let authored = names();
    assert_eq!(authored, proposed);
    assert_eq!(
        authored.get("Revenue").map(String::as_str),
        Some("=Sheet1!$B$2:$B$3")
    );
    assert_eq!(
        authored.get("Units").map(String::as_str),
        Some("=Sheet1!$C$2:$C$3")
    );
    assert_eq!(session.active(), Some(selected.0));
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(names().is_empty());
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 2);
}

/// Native-only: drives Define Name (Excel's New Name dialog) against the workbook service and its
/// Undo history.
#[test]
fn define_name_opens_on_the_selection_and_defines_one_name_in_one_edit() {
    use calc_skin::{InventoryItem, InventoryKind, NameScope};
    use dna_kit::Live;

    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "3");
    select(&page, (2, 2), (3, 3));
    let base = session.stamp().unwrap().model;
    let inventory = session.watch(query::Inventory { kinds: vec![InventoryKind::Names] });
    page.settle();
    let names = || {
        let Live::Ready(answer) = session.read(inventory) else { panic!("the names arrived") };
        answer
            .body
            .into_iter()
            .filter_map(|item| match item {
                InventoryItem::Name { name, formula, scope, hidden: false, .. } => Some((scope, name, formula)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(names().is_empty());
    let workbook = serde_json::to_string(&NameScope::Workbook).unwrap();
    let state = open(&page, "classic.define-name");
    assert_eq!(state.spec.title, "New Name");
    assert_eq!(state.text("define-name.name"), "");
    assert_eq!(state.text("define-name.refers-to"), "=Sheet1!$B$2:$C$3");
    assert_eq!(state.choice("define-name.scope"), Some(workbook.as_str()));
    // OK without a name keeps the dialog open and changes nothing.
    assert!(dialog::accept(session).is_err());
    assert_eq!(dialog::state(session).unwrap().message.as_deref(), Some("The name that you entered is not valid."));
    assert_eq!(session.stamp().unwrap().model, base);
    set(&page, "define-name.name", Value::Text("Revenue".into()));
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Field("define-name.name")), KeyAction::Accept);
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(names(), vec![(NameScope::Workbook, "Revenue".to_owned(), "=Sheet1!$B$2:$C$3".to_owned())]);
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 1);

    // A worksheet scope and a typed reference without its equals sign.
    open(&page, "classic.define-name");
    set(&page, "define-name.scope", Value::Choice(Some(serde_json::to_string(&NameScope::Sheet(page.sheet)).unwrap())));
    set(&page, "define-name.name", Value::Text("Local".into()));
    set(&page, "define-name.refers-to", Value::Text("Sheet1!$B$2".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert!(names().contains(&(NameScope::Sheet(page.sheet), "Local".to_owned(), "=Sheet1!$B$2".to_owned())));
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 2);

    // Each name is one Undo step.
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    assert_eq!(names(), vec![(NameScope::Workbook, "Revenue".to_owned(), "=Sheet1!$B$2:$C$3".to_owned())]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    assert!(names().is_empty());
}

/// Native-only: reads the active cell and adjacent labels over Classic's workbook port.
#[test]
fn define_name_reads_only_current_unambiguous_labels_and_cancel_does_not_edit() {
    let page = Page::open();
    let session = page.session;
    let check = |row, col, expected: &str| {
        select(&page, (row, col), (row, col));
        let before = session.stamp().unwrap().model;
        let state = open(&page, "classic.define-name");
        assert_eq!(state.text("define-name.name"), expected);
        assert_eq!(state.text("define-name.comment"), "");
        set(&page, "define-name.comment", Value::Text("Discard".into()));
        assert!(dialog::close(session));
        page.settle();
        assert_eq!(session.stamp().unwrap().model, before);
    };
    check(1, 1, "");
    enter(&page, 1, 1, "Sales");
    check(1, 1, "Sales");
    check(1, 2, "Sales");
    check(2, 1, "Sales");
    check(2, 2, "");
    enter(&page, 2, 1, "Sales");
    enter(&page, 1, 2, "Costs");
    check(2, 2, "");
    enter(&page, 2, 1, "Apple");
    enter(&page, 2, 2, "West");
    select(&page, (2, 2), (3, 3));
    let before = session.stamp().unwrap().model;
    let state = open(&page, "classic.define-name");
    assert_eq!(state.text("define-name.name"), "Apple");
    assert_eq!(state.text("define-name.refers-to"), "=Sheet1!$B$2:$C$3");
    assert_eq!(state.text("define-name.comment"), "");
    assert!(dialog::close(session));
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before);
    for text in ["A1", "R1C1", "C", "Ship-to"] {
        // Force literal labels even where automatic entry could infer a date or a formula.
        enter(&page, 4, 1, &format!("'{text}"));
        assert_eq!(page.shown(page.at(4, 1)), text, "{:?} {:?}", session.mode(), session.notice());
        check(4, 2, "");
    }
}

/// Native-only: runs the Classic dialog, workbook history and XLSX save and open.
#[test]
fn define_name_suggests_a_label_and_keeps_the_comment_with_the_definition() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 2, "Net sales");
    enter(&page, 2, 2, "42");
    select(&page, (2, 2), (3, 2));
    let before = session.stamp().unwrap().model;
    let state = open(&page, "classic.define-name");
    assert_eq!(state.text("define-name.name"), "Net_sales");
    assert_eq!(state.text("define-name.refers-to"), "=Sheet1!$B$2:$B$3");
    let comment = "North & South\n<2026> \"net\"";
    set(&page, "define-name.comment", Value::Text(comment.into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    let definition = || page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        book.host().model().definitions().names().iter().find(|n| n.name == "Net_sales")
            .map(|n| (n.formula.clone(), n.comment.clone()))
    });
    let expected = || Some(("Sheet1!$B$2:$B$3".to_owned(), Some(comment.to_owned())));
    assert_eq!(definition(), expected());
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    assert_eq!(definition(), None);
    assert!(page.press("Ctrl+y", Focus::Stage));
    page.settle();
    assert_eq!(definition(), expected());
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Names.xlsx".into(), bytes);
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, 0);
    assert_eq!(definition(), expected());
}

/// Native-only: previews worksheet names from all four sides through the shell's workbook port.
#[test]
fn create_names_excludes_all_header_bands_and_cancel_preserves_the_sheet() {
    use calc_skin::{ModelPropertyDiff, NameScope};
    use dna_kit::Seam;

    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "UnusedCorner");
    enter(&page, 2, 3, "Units");
    enter(&page, 3, 2, "RowNorth");
    enter(&page, 4, 5, "RowSouth");
    enter(&page, 5, 4, "Budget");
    let selected = select(&page, (2, 2), (5, 5));
    let base = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+Shift+F3", Focus::Stage));
    dialog::poll(session);
    for id in [
        "create-names.top",
        "create-names.left",
        "create-names.bottom",
        "create-names.right",
    ] {
        set(&page, id, Value::Flag(Some(true)));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let Seam::Review(preview) = session.seam() else {
        panic!("review the proposed names")
    };
    let proposed = preview
        .properties
        .into_iter()
        .map(|diff| match diff {
            ModelPropertyDiff::DefinedName {
                scope: NameScope::Workbook,
                before: None,
                after: Some(name),
            } => (name.name, name.formula),
            property => panic!("unexpected property {property:?}"),
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        proposed,
        [
            ("Budget".into(), "=Sheet1!$D$3:$D$4".into()),
            ("RowNorth".into(), "=Sheet1!$C$3:$D$3".into()),
            ("RowSouth".into(), "=Sheet1!$C$4:$D$4".into()),
            ("Units".into(), "=Sheet1!$C$3:$C$4".into()),
        ]
        .into_iter()
        .collect()
    );
    session.cancel();
    page.settle();
    assert!(matches!(session.seam(), Seam::Idle));
    assert_eq!(session.stamp().unwrap().model, base);
    assert_eq!(session.active(), Some(selected.0));
}

/// Native-only: drives Group and Ungroup on a cell range over the shell's packet carrier.
#[test]
fn group_and_ungroup_ask_rows_or_columns_for_a_cell_range() {
    let page = Page::open();
    let session = page.session;
    select(&page, (2, 2), (4, 3));
    assert!(page.press("Alt+Shift+ArrowRight", Focus::Stage));
    dialog::poll(session);
    let group = dialog::state(session).unwrap();
    assert_eq!((group.spec.title, group.choice("outline.axis")), ("Group", Some("rows")));
    set(&page, "outline.axis", Value::Choice(Some("columns".into())));
    dialog::accept(session).unwrap();
    page.settle();
    let bands = geometry(&page);
    assert_eq!((bands.row_groups.len(), bands.column_groups.iter().map(|g| (g.first, g.last)).collect::<Vec<_>>()), (0, vec![(2, 3)]));
    // Ungroup asks the same question; Cancel leaves the outline alone.
    assert!(page.press("Alt+Shift+ArrowLeft", Focus::Stage));
    dialog::poll(session);
    assert_eq!(dialog::state(session).unwrap().spec.title, "Ungroup");
    assert!(dialog::close(session));
    assert_eq!(geometry(&page).column_groups.len(), 1);
    assert!(page.press("Alt+Shift+ArrowLeft", Focus::Stage));
    dialog::poll(session);
    set(&page, "outline.axis", Value::Choice(Some("columns".into())));
    dialog::accept(session).unwrap();
    page.settle();
    assert!(geometry(&page).column_groups.is_empty());
}

fn key_tip(page: &Page, keys: &[&str]) {
    assert!(page.press("F10", Focus::Stage));
    for key in keys {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
}

/// Native-only: exercises Format Cells, the consent dialog and Undo through the shell service.
#[test]
fn format_cells_confirms_a_destructive_merge_before_applying_any_format() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 3, "=6*7");
    let area = select(&page, (2, 2), (2, 3));
    let before = session.stamp().unwrap().model;
    let ask = || {
        assert!(page.press("Ctrl+1", Focus::Stage));
        dialog::poll(session);
        dialog::show(session, "alignment");
        set(&page, "align.merge", Value::Flag(Some(true)));
        set(&page, "align.horizontal", Value::Choice(Some("right".into())));
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(dialog::open(session), Some("merge-warning"));
        assert_eq!(session.stamp().unwrap().model, before);
        assert_eq!(page.shown(area.1), "42");
        assert_eq!(format_of(&page, area).common.horizontal, Some(HorizontalAlignment::General));
    };
    ask();
    assert!(dialog::close(session));
    page.settle();
    assert!(geometry(&page).merges.is_empty());
    ask();
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(geometry(&page).merges, vec![area]);
    assert_eq!(format_of(&page, area).common.horizontal, Some(HorizontalAlignment::Right));
    assert_eq!(page.shown(area.1), "");
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(page.shown(area.1), "42");
    assert_eq!(format_of(&page, area).common.horizontal, Some(HorizontalAlignment::General));
}

/// Native-only: exercises overlapping Classic commands, consent and history through the shell service.
#[test]
fn classic_merge_center_formats_the_whole_expanded_rectangle() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 4, 2, "=6*7");
    let original = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    assert_eq!(geometry(&page).merges, vec![original]);

    // ww23 Merge.overlap expands C3:D4 to B2:D4. B4 is outside the requested
    // rectangle, but will be cleared. The retained B2 must also be centred.
    select(&page, (3, 3), (4, 4));
    let before = session.stamp().unwrap().model;
    key_tip(&page, &["h", "m", "c"]);
    dialog::poll(session);
    assert_eq!(dialog::open(session), Some("merge-warning"));
    assert_eq!(session.stamp().unwrap().model, before);
    dialog::accept(session).unwrap();
    page.settle();
    let expanded = Area(page.at(2, 2), page.at(4, 4));
    assert_eq!(geometry(&page).merges, vec![expanded]);
    assert_eq!(session.active(), Some(expanded.0));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![expanded] });
    assert_eq!(page.shown(expanded.0), "North");
    assert_eq!(page.shown(page.at(4, 2)), "");
    assert_eq!(format_of(&page, expanded).common.horizontal, Some(HorizontalAlignment::Center));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, vec![original]);
    assert_eq!(page.shown(page.at(4, 2)), "42");
    assert_eq!(format_of(&page, expanded).common.horizontal, Some(HorizontalAlignment::General));
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, vec![expanded]);
    assert_eq!(format_of(&page, expanded).common.horizontal, Some(HorizontalAlignment::Center));
}

/// Native-only: drives Home > Merge & Center through the Classic key tips and the workbook
/// service (dc-971p.73), with the warning Excel gives before it discards values, Undo and a saved XLSX.
#[test]
fn classic_merge_key_tips_merge_center_across_and_unmerge_with_a_warning() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 2, 3, "East");
    enter(&page, 3, 2, "7");
    let area = select(&page, (2, 2), (3, 4));
    let before = session.stamp().unwrap().model;

    // Merge & Center over values outside the upper-left cell asks first; Escape changes nothing.
    key_tip(&page, &["h", "m", "c"]);
    dialog::poll(session);
    assert_eq!(dialog::open(session), Some("merge-warning"));
    let warning = dialog::state(session).unwrap();
    assert_eq!(warning.spec.tabs[0].fields[0].label,
        "Merging cells only keeps the upper-left value and discards other values.");
    assert_eq!(dialog::key(session, &key("Escape", false, false), DialogFocus::Frame), KeyAction::Cancel);
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.stamp().unwrap().model, before);
    assert_eq!(format_of(&page, area).common.merge, Some(false));

    // OK merges B2:D3 into B2, centred, and clears the other values.
    key_tip(&page, &["h", "m", "c"]);
    dialog::poll(session);
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(dialog::open(session), None);
    let merged = format_of(&page, area).common;
    assert_eq!((merged.merge, merged.horizontal), (Some(true), Some(HorizontalAlignment::Center)));
    assert_eq!(geometry(&page).merges, vec![area]);
    assert_eq!(page.shown(page.at(2, 2)), "North");
    assert_eq!((page.shown(page.at(2, 3)), page.shown(page.at(3, 2))), (String::new(), String::new()));

    // Merge & Center over a merged cell splits it, without a question.
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(dialog::open(session), None);
    assert!(geometry(&page).merges.is_empty());

    // One Undo merges again, the next restores the values the merge cleared.
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, vec![area]);
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(geometry(&page).merges.is_empty());
    assert_eq!((page.shown(page.at(2, 3)), page.shown(page.at(3, 2))), ("East".to_owned(), "7".to_owned()));
    assert_eq!(format_of(&page, area).common.horizontal, Some(HorizontalAlignment::General));

    // Merge Across keeps the first value of each row: only C2 is lost, so it asks once.
    key_tip(&page, &["h", "m", "a"]);
    dialog::poll(session);
    assert_eq!(dialog::open(session), Some("merge-warning"));
    dialog::accept(session).unwrap();
    page.settle();
    let rows = vec![Area(page.at(2, 2), page.at(2, 4)), Area(page.at(3, 2), page.at(3, 4))];
    assert_eq!(geometry(&page).merges, rows);
    assert_eq!((page.shown(page.at(2, 3)), page.shown(page.at(3, 2))), (String::new(), "7".to_owned()));
    assert_eq!(format_of(&page, area).common.horizontal, Some(HorizontalAlignment::General));

    // Unmerge Cells splits every merged cell the selection meets.
    key_tip(&page, &["h", "m", "u"]);
    assert_eq!(dialog::open(session), None);
    assert!(geometry(&page).merges.is_empty());

    // Merge Cells needs no question when only the upper-left cell holds a value, and does not centre.
    let empty = select(&page, (5, 2), (6, 3));
    enter(&page, 5, 2, "South");
    select(&page, (5, 2), (6, 3));
    key_tip(&page, &["h", "m", "m"]);
    assert_eq!(dialog::open(session), None);
    assert_eq!(geometry(&page).merges, vec![empty]);
    assert_eq!(format_of(&page, empty).common.horizontal, Some(HorizontalAlignment::General));

    // The merged cell survives save and reopen.
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Merged.xlsx".into(), bytes);
    page.settle();
    let Some(calc_skin::grid::Key(sheet, generation, _, _)) = session.active() else { panic!("an active cell") };
    let reopened = calc_skin::grid::Sheet(sheet, generation);
    let merges = geometry_on(&page, reopened).merges;
    assert_eq!(merges.len(), 1);
    assert_eq!((merges[0].0.2, merges[0].0.3, merges[0].1.2, merges[0].1.3), (5, 2, 6, 3));
}

/// Native-only: exercises Classic clipboard keys, undo and the saved workbook.
#[test]
fn classic_merge_clipboard_pastes_complete_tiles_with_their_formulas() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 1, "7");
    enter(&page, 5, 1, "3");
    enter(&page, 7, 1, "5");
    enter(&page, 2, 2, "=A2*6");
    let source = select(&page, (2, 2), (3, 4));
    session.command("classic.merge-center").unwrap();
    page.settle();
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (5, 2), (8, 4));
    let before = session.stamp().unwrap().model.0;
    assert!(page.press("Ctrl+V", Focus::Stage));
    let top = Area(page.at(5, 2), page.at(6, 4));
    let bottom = Area(page.at(7, 2), page.at(8, 4));
    assert_eq!(geometry(&page).merges, [source, top, bottom]);
    assert_eq!(session.stamp().unwrap().model.0, before + 1);
    assert_eq!(page.shown(top.0), "18");
    assert_eq!(page.shown(bottom.0), "30");
    assert_eq!(format_of(&page, bottom).common.horizontal, Some(HorizontalAlignment::Center));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [source]);
    assert_eq!(page.shown(top.0), "");
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [source, top, bottom]);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Copied.xlsx".into(), bytes);
    page.settle();
    let calc_skin::grid::Key(sheet, generation, _, _) = session.active().unwrap();
    let merges = geometry_on(&page, calc_skin::grid::Sheet(sheet, generation)).merges;
    let rects: Vec<_> = merges.iter().map(|Area(a, b)| (a.2, a.3, b.2, b.3)).collect();
    assert_eq!(rects, [(2, 2, 3, 4), (5, 2, 6, 4), (7, 2, 8, 4)]);
}

/// Native-only: exercises Home Paste through Classic's workbook clipboard.
#[test]
fn classic_merge_paste_no_borders_keeps_the_merged_formula_and_rejects_a_split_drop() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 1, "7");
    enter(&page, 5, 1, "3");
    enter(&page, 2, 2, "=A2*6");
    let source = select(&page, (2, 2), (3, 4));
    session.command("classic.merge-center").unwrap();
    page.settle();
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (5, 2), (5, 2));
    session.command("classic.paste-no-borders").unwrap();
    page.settle();
    let copy = Area(page.at(5, 2), page.at(6, 4));
    assert_eq!(geometry(&page).merges, [source, copy]);
    assert_eq!(page.shown(copy.0), "18");
    assert_eq!(format_of(&page, copy).common.horizontal, Some(HorizontalAlignment::Center));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [source]);
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [source, copy]);
    select(&page, (2, 2), (3, 4));
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (4, 2), (4, 2));
    let before = session.stamp().unwrap().model;
    session.command("classic.paste-no-borders").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before);
    assert_eq!(geometry(&page).merges, [source, copy]);
    assert_eq!(page.shown(copy.0), "18");
}

/// Native-only: runs the Classic range drag commands and opens the saved XLSX.
#[test]
fn classic_merge_border_transfers_keep_the_rectangles_and_cells_in_one_edit() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    enter(&page, 1, 1, "=B2");
    let source = select(&page, (2, 2), (4, 4));
    session.command("classic.merge-center").unwrap();
    page.settle();
    let transfer = |command: &'static str, to| {
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new(command),
            args: serde_json::json!(to),
        }).unwrap();
        page.settle();
    };
    let copy = Area(page.at(6, 2), page.at(8, 4));
    let moved = Area(page.at(2, 6), page.at(4, 8));
    let base = session.stamp().unwrap().model.0;
    transfer("grid.copy-range", copy);
    assert_eq!(geometry(&page).merges, [source, copy]);
    assert_eq!(page.shown(copy.0), "42");
    assert_eq!(session.active(), Some(copy.0));
    select(&page, (2, 2), (4, 4));
    transfer("grid.move-range", moved);
    assert_eq!(geometry(&page).merges, [moved, copy]);
    assert_eq!(page.shown(moved.0), "42");
    assert_eq!(page.shown(source.0), "");
    assert_eq!(page.shown(page.at(1, 1)), "42");
    assert_eq!(session.stamp().unwrap().model.0, base + 2);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [source, copy]);
    assert_eq!(page.shown(source.0), "42");
    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, [moved, copy]);
    select(&page, (2, 6), (4, 8));
    transfer("grid.move-range", Area(page.at(5, 3), page.at(7, 5)));
    assert_eq!(session.stamp().unwrap().model.0, base + 4);
    assert_eq!(geometry(&page).merges, [moved, copy]);
    assert_eq!(page.shown(moved.0), "42");
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Transferred.xlsx".into(), bytes);
    page.settle();
    let calc_skin::grid::Key(sheet, generation, _, _) = session.active().unwrap();
    let merges = geometry_on(&page, calc_skin::grid::Sheet(sheet, generation)).merges;
    let rects: Vec<_> = merges.iter().map(|Area(a, b)| (a.2, a.3, b.2, b.3)).collect();
    assert_eq!(rects, [(2, 6, 4, 8), (6, 2, 8, 4)]);
}

/// Native-only: uses the Classic worksheet switch and the host's cut history.
#[test]
fn classic_merge_border_move_carries_multiple_rectangles_across_sheets() {
    use calc_skin::grid::Key;
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 3, 2, "South");
    let source = select(&page, (2, 2), (3, 4));
    session.command("classic.merge-across").unwrap();
    page.settle();
    let original = geometry(&page).merges;
    assert_eq!(original.len(), 2);
    assert!(page.press("Shift+F11", Focus::Stage));
    let other = session.summary().unwrap().sheets[0].sheet;
    assert_ne!(other, page.sheet);
    let at = |r, c| Key(other.0, other.1, r, c);
    session.select_cell(at(1, 1));
    page.settle();
    let before = session.stamp().unwrap().model;
    let target = Area(at(4, 3), at(5, 5));
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("grid.move-range"),
        args: serde_json::json!({ "from": source, "to": target }),
    }).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(geometry_on(&page, other).merges, [Area(at(4, 3), at(4, 5)), Area(at(5, 3), at(5, 5))]);
    assert_eq!(page.shown(target.0), "North");
    assert_eq!(page.shown(at(5, 3)), "South");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(geometry(&page).merges, original);
    assert!(geometry_on(&page, other).merges.is_empty());
    assert_eq!(page.shown(source.0), "North");
}

/// Native-only: reopens an XLSX through the Classic workbook service.
#[test]
fn classic_merge_can_toggle_the_initial_selection_after_reopen() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "=6*7");
    select(&page, (1, 1), (2, 3));
    key_tip(&page, &["h", "m", "c"]);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Merged.xlsx".into(), bytes);
    page.settle();
    let at = session.active().unwrap();
    let sheet = calc_skin::grid::Sheet(at.0, at.1);
    let merged = Area(at, calc_skin::grid::Key(at.0, at.1, 2, 3));
    assert_eq!((at.2, at.3), (1, 1));
    assert_eq!(session.entry(), "=6*7");
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet, areas: vec![merged] });
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry_on(&page, sheet).merges.is_empty());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry_on(&page, sheet).merges, [merged]);
}

/// Native-only: uses Classic Go To, merge commands and the workbook service.
#[test]
fn classic_merge_go_to_a_covered_address_selects_the_anchor_and_the_whole_rectangle() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, vec![merged]);
    session.go_to("A1".into());
    page.settle();
    session.go_to("C3".into());
    page.settle();
    assert_eq!(session.active(), Some(merged.0));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![merged] });
    assert_eq!(session.entry(), "North");
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    session.command("edit.undo").unwrap();
    page.settle();
    session.go_to("A1:C2".into());
    page.settle();
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![Area(page.at(1, 1), merged.1)],
    });
}

/// Native-only: uses the Classic session and workbook service.
#[test]
fn classic_merge_reverse_drag_keeps_the_surviving_cell_active() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    enter(&page, 3, 4, "East");
    let merged = select(&page, (2, 2), (3, 4));
    let mut selection = session.selection().unwrap();
    selection.active = Some(merged.1);
    session.select(selection);
    page.settle();
    assert_eq!(session.entry(), "East");
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(dialog::open(session), Some("merge-warning"));
    dialog::accept(session).unwrap();
    page.settle();
    let check = || {
        assert_eq!(geometry(&page).merges, vec![merged]);
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.entry(), "=6*7");
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![merged] });
    };
    check();
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(session.active(), Some(merged.1));
    assert_eq!(session.entry(), "East");
    session.command("edit.redo").unwrap();
    page.settle();
    check();
}

/// Native-only: uses Classic Find and Merge commands through the shell's packet carrier.
#[test]
fn classic_merge_find_selects_the_whole_merge_without_trapping_find_next() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 5, 1, "North");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+F", Focus::Stage));
    dialog::poll(session);
    set(&page, "find.what", Value::Text("North".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let check = || {
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![merged] });
    };
    check();
    assert!(dialog::close(session));
    assert!(page.press("Shift+F4", Focus::Stage));
    page.settle();
    assert_eq!(session.active(), Some(page.at(5, 1)));
    assert!(page.press("Shift+F4", Focus::Stage));
    page.settle();
    check();
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(session.entry(), "North");
}

/// Native-only: drives Classic selection entry and Unmerge through the real workbook service.
#[test]
fn classic_merge_ctrl_enter_fills_each_anchor_once_and_leaves_covered_cells_empty() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 1, "7");
    enter(&page, 3, 1, "9");
    select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "a"]);
    assert_eq!(geometry(&page).merges.len(), 2);
    session.edit_text("=A2*2".into());
    assert!(page.press("Ctrl+Enter", Focus::Editor));
    assert_eq!(page.shown(page.at(2, 2)), "14");
    assert_eq!(page.shown(page.at(3, 2)), "18");
    key_tip(&page, &["h", "m", "u"]);
    assert!(geometry(&page).merges.is_empty());
    for row in 2..=3 {
        for column in 3..=4 {
            assert_eq!(page.shown(page.at(row, column)), "", "{row}, {column}");
        }
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges.len(), 2);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(3, 2)), "");
}

/// Native-only: drives Classic corner navigation through the shell's packet carrier.
#[test]
fn classic_merge_ctrl_period_visits_each_distinct_corner_anchor() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    assert!(page.press("Ctrl+.", Focus::Stage));
    assert_eq!(session.active(), Some(merged.0));
    let area = select(&page, (2, 1), (3, 4));
    for at in [merged.0, page.at(3, 1), area.0, merged.0] {
        assert!(page.press("Ctrl+.", Focus::Stage));
        assert_eq!(session.active(), Some(at));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![area] });
    }
    assert_eq!(session.entry(), "=6*7");
}

/// Native-only: drives the Classic shell and its workbook service.
#[test]
fn classic_merge_select_active_cell_keeps_the_whole_merge_for_the_toggle() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![Area(merged.0, page.at(3, 5))],
    });
    assert!(page.press("Shift+Backspace", Focus::Stage));
    assert_eq!(session.active(), Some(merged.0));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![merged],
    });
    assert_eq!(session.entry(), "=6*7");
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(page.shown(merged.0), "42");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges, vec![merged]);
}

/// Native-only: drives Go To Special and selection commands through the Classic shell.
#[test]
fn classic_merge_special_and_precedent_hits_keep_the_merge_for_the_toggle() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    select(&page, (1, 1), (1, 1));
    session.select_special(query::SpecialCellsOf {
        areas: vec![Area(page.at(1, 1), page.at(1, 1))],
        active: page.at(1, 1),
        kind: calc_skin::SpecialCells::Formulas(calc_skin::ValueKinds::ALL),
    });
    page.settle();
    let check = || {
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![merged],
        });
        assert_eq!(session.entry(), "=6*7");
    };
    check();
    enter(&page, 5, 1, "=B2");
    select(&page, (5, 1), (5, 1));
    assert!(page.press("Ctrl+[", Focus::Stage));
    check();
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(page.shown(page.at(5, 1)), "42");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges, vec![merged]);
    check();
}

/// Native-only: uses Classic's Print Area key tips and saves and reopens the workbook.
#[test]
fn page_setup_add_to_print_area_extends_only_rectangles_and_appends_separate_pages() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "West");
    enter(&page, 4, 3, "South");
    enter(&page, 6, 5, "=6*7");
    let read = || {
        let calc_skin::grid::Key(sheet, generation, _, _) = session.active().unwrap();
        let request = query::PageSetupOf { sheet: calc_skin::grid::Sheet(sheet, generation) };
        let answer = page.port.ask(request.request(), page::BUDGET).unwrap();
        query::PageSetupOf::decode(answer).unwrap().body.print_area.unwrap()
    };
    select(&page, (2, 2), (3, 3));
    key_tip(&page, &["p", "r", "s"]);
    let first = select(&page, (4, 2), (4, 3));
    let second = Area(page.at(6, 5), page.at(7, 6));
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![first, second] };
    session.select(selection);
    page.settle();
    let before = session.stamp().unwrap().model;
    key_tip(&page, &["p", "r", "a"]);
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    let combined = "$B$2:$C$4,$E$6:$F$7";
    assert_eq!(read(), combined);
    let request = query::PrintPreviewOf { sheet: page.sheet };
    let preview = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
    assert_eq!(preview.plan.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [Area(page.at(2, 2), first.1), second]);
    assert!(preview.cells.cells.iter().any(|c| c.at == second.0 && c.text == "42"));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(read(), "$B$2:$C$3");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(read(), combined);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Areas.xlsx".into(), bytes);
    page.settle();
    assert_eq!(read(), combined);
}

/// Native-only: drives the Classic Print Titles command through the shell, history and XLSX.
#[test]
fn page_setup_print_titles_repeats_selected_rows_and_columns_on_each_body_page() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "Region");
    enter(&page, 2, 2, "=6*7");
    enter(&page, 4, 4, "West");
    enter(&page, 7, 6, "South");
    let titles = select(&page, (1, 1), (2, 2));
    let before = session.stamp().unwrap().model;
    key_tip(&page, &["p", "i"]);
    page.settle();
    dialog::poll(session);
    let opened = dialog::state(session).unwrap();
    assert_eq!(opened.spec.tabs[opened.tab].id, "sheet");
    assert_eq!((opened.text("sheet.rows"), opened.text("sheet.columns")), ("", ""));
    dialog::press(session, "sheet.use-rows");
    dialog::press(session, "sheet.use-columns");
    let filled = dialog::state(session).unwrap();
    assert_eq!((filled.text("sheet.rows"), filled.text("sheet.columns")), ("$1:$2", "$A:$B"));
    for (field, value) in [("sheet.area", "D4:F7"), ("breaks.rows", "6"), ("breaks.columns", "5")] {
        set(&page, field, Value::Text(value.into()));
    }
    assert_eq!(session.stamp().unwrap().model, before);
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let printed = preview();
    assert_eq!(printed.plan.pages.len(), 4);
    for (part, (top, left, bottom, right)) in printed.plan.pages.iter().zip([
        (4, 4, 5, 4), (6, 4, 7, 4), (4, 5, 5, 6), (6, 5, 7, 6),
    ]) {
        let body = Area(page.at(top, left), page.at(bottom, right));
        assert_eq!(part.body, body);
        assert_eq!(part.regions.iter().map(|r| r.area).collect::<Vec<_>>(), [
            titles, Area(page.at(1, left), page.at(2, right)), Area(page.at(top, 1), page.at(bottom, 2)), body,
        ]);
    }
    assert!(printed.cells.cells.iter().any(|c| c.at == titles.1 && c.text == "42"));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().plan.pages.len(), 1);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(preview().plan, printed.plan);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Titles.xlsx".into(), bytes);
    page.settle();
    let again = open(&page, dna_kit::dialogs::page_setup::PRINT_TITLES);
    assert_eq!((again.text("sheet.rows"), again.text("sheet.columns")), ("$1:$2", "$A:$B"));
    assert_eq!(again.text("sheet.area"), "$D$4:$F$7");
}

/// Native-only: drives Format Cells and workbook history through the Classic shell.
#[test]
fn classic_merge_format_cells_can_unmerge_and_add_inside_borders_in_one_edit() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let area = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    let check = |merged: bool| {
        let edges = format_of(&page, area).common.borders;
        let inside = if merged { EdgeStroke::NONE } else {
            EdgeStroke { line: BorderLine::Double, color: FormatColor::Automatic }
        };
        assert_eq!([edges.inside_horizontal, edges.inside_vertical], [Some(inside); 2]);
        assert_eq!([edges.left, edges.right, edges.top, edges.bottom], [Some(EdgeStroke::NONE); 4]);
        assert_eq!(geometry(&page).merges, if merged { vec![area] } else { vec![] });
        assert_eq!(page.shown(area.0), "42");
    };
    check(true);
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "alignment");
    set(&page, "align.merge", Value::Flag(Some(false)));
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("double".into())));
    dialog::press(session, "border.preset-inside");
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    check(false);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(true);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(false);
}

/// Native-only: uses the Classic shell and the workbook service.
#[test]
fn classic_merge_format_cells_protects_only_neighbours_on_changed_sides() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 4, "=6*7");
    let neighbour = select(&page, (2, 4), (3, 5));
    key_tip(&page, &["h", "m", "m"]);
    let area = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "a"]);
    let merges = geometry(&page).merges;
    assert_eq!(merges.len(), 3);
    let apply = |side| {
        assert!(page.press("Ctrl+1", Focus::Stage));
        dialog::poll(session);
        dialog::show(session, "border");
        set(&page, "border.style", Value::Choice(Some("double".into())));
        dialog::press(session, "border.inside-horizontal");
        dialog::press(session, side);
        dialog::accept(session).unwrap();
        page.settle();
    };
    let check = |line| {
        let edges = format_of(&page, area).common.borders;
        let expected = Some(EdgeStroke { line, color: FormatColor::Automatic });
        assert_eq!([edges.left, edges.inside_horizontal], [expected; 2]);
        assert_eq!(edges.right, Some(EdgeStroke::NONE));
        assert_eq!(format_of(&page, neighbour).common.borders.left, Some(EdgeStroke::NONE));
        assert_eq!(geometry(&page).merges, merges);
        assert_eq!(page.shown(neighbour.0), "42");
    };
    let before = session.stamp().unwrap().model;
    apply("border.right");
    assert_eq!(session.stamp().unwrap().model, before);
    check(BorderLine::None);
    apply("border.left");
    check(BorderLine::Double);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(BorderLine::None);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(BorderLine::Double);
}

/// Native-only: drives Format Cells and workbook history through the Classic shell.
#[test]
fn classic_merge_format_cells_can_separate_parallel_merges_without_cutting_them() {
    for across in [true, false] {
        let page = Page::open();
        let session = page.session;
        enter(&page, 2, 2, "West");
        let other = if across { page.at(3, 2) } else { page.at(2, 3) };
        enter(&page, other.2, other.3, "=6*7");
        if across {
            select(&page, (2, 2), (3, 3));
            key_tip(&page, &["h", "m", "a"]);
        } else {
            for column in 2..=3 {
                select(&page, (2, column), (3, column));
                key_tip(&page, &["h", "m", "m"]);
            }
        }
        let area = select(&page, (2, 2), (3, 3));
        assert_eq!(geometry(&page).merges.len(), 2);
        let check = |line| {
            let edges = format_of(&page, area).common.borders;
            let separator = Some(EdgeStroke { line, color: FormatColor::Automatic });
            let none = Some(EdgeStroke::NONE);
            let inside = [edges.inside_horizontal, edges.inside_vertical];
            assert_eq!(inside, if across { [separator, none] } else { [none, separator] });
            assert_eq!([edges.top, edges.bottom, edges.left, edges.right], [none; 4]);
            assert_eq!(page.shown(area.0), "West");
            assert_eq!(page.shown(other), "42");
        };
        let apply = |edge| {
            assert!(page.press("Ctrl+1", Focus::Stage));
            dialog::poll(session);
            dialog::show(session, "border");
            set(&page, "border.style", Value::Choice(Some("double".into())));
            dialog::press(session, edge);
            dialog::accept(session).unwrap();
            page.settle();
        };
        let horizontal = "border.inside-horizontal";
        let vertical = "border.inside-vertical";
        apply(if across { horizontal } else { vertical });
        check(BorderLine::Double);
        assert!(page.press("Ctrl+z", Focus::Stage));
        check(BorderLine::None);
        assert!(page.press("Ctrl+y", Focus::Stage));
        check(BorderLine::Double);
        let before = session.stamp().unwrap().model;
        apply(if across { vertical } else { horizontal });
        assert_eq!(session.stamp().unwrap().model, before);
        check(BorderLine::Double);
        key_tip(&page, &["h", "m", "u"]);
        assert!(geometry(&page).merges.is_empty());
        check(BorderLine::Double);
    }
}

/// Native-only: drives Classic Merge Across, border commands and Format Cells through the shell.
#[test]
fn classic_merge_across_accepts_an_outline_around_complete_rows() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "West");
    enter(&page, 3, 2, "=6*7");
    let area = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "a"]);
    let rows = [Area(area.0, page.at(2, 4)), Area(page.at(3, 2), area.1)];
    let outline = |line| {
        let edges = format_of(&page, area).common.borders;
        let edge = Some(EdgeStroke { line, color: FormatColor::Automatic });
        assert_eq!([edges.top, edges.right, edges.bottom, edges.left], [edge; 4]);
        assert_eq!([edges.inside_horizontal, edges.inside_vertical], [Some(EdgeStroke::NONE); 2]);
        assert_eq!(page.shown(rows[0].0), "West");
        assert_eq!(page.shown(rows[1].0), "42");
    };
    assert_eq!(geometry(&page).merges, rows);
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    outline(BorderLine::Thin);
    assert!(page.press("Ctrl+z", Focus::Stage));
    outline(BorderLine::None);
    assert!(page.press("Ctrl+y", Focus::Stage));
    outline(BorderLine::Thin);
    key_tip(&page, &["h", "b", "n"]);
    outline(BorderLine::None);
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("double".into())));
    assert_eq!(dialog::key(session, &key("o", true, false), DialogFocus::Frame), KeyAction::Press("border.preset-outline"));
    dialog::accept(session).unwrap();
    page.settle();
    outline(BorderLine::Double);
    assert_eq!(geometry(&page).merges, rows);
    let unchanged = session.stamp().unwrap().model;
    key_tip(&page, &["h", "b", "a"]);
    assert_eq!(session.stamp().unwrap().model, unchanged);
    key_tip(&page, &["h", "m", "u"]);
    assert!(geometry(&page).merges.is_empty());
    outline(BorderLine::Double);
}

/// Native-only: uses Classic commands, Format Cells and an XLSX save and reopen.
#[test]
fn classic_merge_outline_survives_undo_reopen_and_unmerge() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let area = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    let outline = |line| {
        let edges = format_of(&page, area).common.borders;
        let edge = Some(EdgeStroke { line, color: FormatColor::Automatic });
        assert_eq!([edges.top, edges.right, edges.bottom, edges.left], [edge; 4]);
        assert_eq!([edges.inside_horizontal, edges.inside_vertical], [Some(EdgeStroke::NONE); 2]);
        assert_eq!(page.shown(area.0), "42");
    };
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    outline(BorderLine::Thin);
    assert!(page.press("Ctrl+z", Focus::Stage));
    outline(BorderLine::None);
    assert_eq!(geometry(&page).merges, vec![area]);
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("double".into())));
    assert_eq!(dialog::key(session, &key("o", true, false), DialogFocus::Frame), KeyAction::Press("border.preset-outline"));
    dialog::accept(session).unwrap();
    page.settle();
    outline(BorderLine::Double);
    key_tip(&page, &["h", "b", "n"]);
    outline(BorderLine::None);
    assert!(page.press("Ctrl+z", Focus::Stage));
    outline(BorderLine::Double);
    let unchanged = session.stamp().unwrap().model;
    key_tip(&page, &["h", "b", "a"]);
    assert_eq!(session.stamp().unwrap().model, unchanged, "internal lines still refuse");
    select(&page, (2, 1), (3, 1));
    key_tip(&page, &["h", "b", "r"]);
    assert_eq!(session.stamp().unwrap().model, unchanged, "neighbouring merge still refuses");
    select(&page, (2, 2), (3, 3));
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, unchanged, "a partial merge still refuses");
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Outline.xlsx".into(), bytes);
    page.settle();
    assert_eq!(geometry(&page).merges, vec![area]);
    outline(BorderLine::Double);
    select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "u"]);
    assert!(geometry(&page).merges.is_empty());
    outline(BorderLine::Double);
}

/// Native-only: uses the Classic Page Setup dialog, preview, history and XLSX.
#[test]
fn page_setup_uses_the_opening_selection_and_preserves_untouched_fractional_margins() {
    use dna_kit::dialogs::page_setup::{OPEN, PRINT_TITLES};
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    enter(&page, 6, 5, "West");
    open(&page, OPEN);
    set(&page, "margins.left", Value::Text("0.625".into()));
    set(&page, "margins.header", Value::Text("0.3125".into()));
    set(&page, "sheet.area", Value::Text("A1:A2".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let original = preview().plan;
    assert_eq!((original.margins[0], original.margins[4]), (60., 30.));
    let first = select(&page, (2, 2), (3, 4));
    let second = Area(page.at(6, 5), page.at(7, 6));
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![first, second] };
    session.select(selection);
    page.settle();
    let before = session.stamp().unwrap().model;
    let opened = open(&page, PRINT_TITLES);
    assert_eq!(opened.text("sheet.area"), "$A$1:$A$2");
    dialog::press(session, "sheet.use-area");
    set(&page, "margins.top", Value::Text("0.875".into()));
    assert_eq!(session.stamp().unwrap().model, before);
    dialog::accept(session).unwrap();
    page.settle();
    let printed = preview().plan;
    assert_eq!((printed.margins[0], printed.margins[2], printed.margins[4]), (60., 84., 30.));
    assert_eq!(printed.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [first, second]);
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().plan, original);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(preview().plan, printed);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Margins.xlsx".into(), bytes);
    page.settle();
    assert_eq!(preview().plan, printed);
}

/// Native-only: uses the Classic shell to edit the same range before and after a merge.
#[test]
fn classic_merge_format_cells_none_removes_preexisting_inside_borders() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let area = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "b", "a"]);
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("thin".into())));
    dialog::press(session, "border.diagonal-up");
    dialog::accept(session).unwrap();
    page.settle();
    key_tip(&page, &["h", "m", "m"]);
    let check = |line| {
        let edges = format_of(&page, area).common.borders;
        let edge = Some(EdgeStroke { line, color: FormatColor::Automatic });
        assert_eq!([edges.left, edges.right, edges.top, edges.bottom], [edge; 4]);
        assert_eq!([edges.inside_horizontal, edges.inside_vertical], [edge; 2]);
        assert_eq!(edges.diagonal_up, edge);
        assert_eq!(edges.diagonal_down, Some(EdgeStroke::NONE));
        assert_eq!(page.shown(area.0), "42");
    };
    check(BorderLine::Thin);
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    dialog::press(session, "border.preset-none");
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(geometry(&page).merges, [area]);
    check(BorderLine::None);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(BorderLine::Thin);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(BorderLine::None);
    key_tip(&page, &["h", "m", "u"]);
    assert!(geometry(&page).merges.is_empty());
    check(BorderLine::None);
}

/// Native-only: uses the Classic shell to open and save a sheet with custom paper dimensions.
#[test]
fn page_setup_replaces_custom_dimensions_only_on_an_explicit_paper_change() {
    use calc_host::{PageSetupChange, SkinIntent, WorkbookCommand};
    use dna_kit::dialogs::page_setup::OPEN;
    let page = Page::open();
    let session = page.session;
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let change = PageSetupChange {
            attributes: [("paperSize", "1"), ("paperWidth", "6in"), ("paperHeight", "9in")]
                .map(|(key, value)| ("pageSetup".into(), key.into(), Some(value.into()))).into(),
            print_area: Some("A1:F12".into()),
            ..Default::default()
        };
        let applied = book.dispatch(SkinIntent::Command(WorkbookCommand::PageSetup {
            sheet: page.sheet.id(), revision: book.host().revision().get(), change,
        }));
        assert!(applied.accepted(), "{applied:?}");
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Custom.xlsx".into(), bytes);
    page.settle();
    let paper = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let doc = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        (doc.plan.paper_width, doc.plan.paper_height)
    };
    assert_eq!(paper(), (576., 864.));
    let opened = open(&page, OPEN);
    assert_eq!(opened.choice("page.paper"), Some("custom"));
    set(&page, "page.orientation", Value::Choice(Some("landscape".into())));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(paper(), (864., 576.));
    open(&page, OPEN);
    set(&page, "page.paper", Value::Choice(Some("1".into())));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(paper(), (1056., 816.));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(paper(), (864., 576.));
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(paper(), (1056., 816.));
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Letter.xlsx".into(), bytes);
    page.settle();
    assert_eq!(paper(), (1056., 816.));
}

/// Native-only: uses Classic preview and the Page Setup dialog against the workbook session.
#[test]
fn page_setup_preview_paper_and_orientation_refresh_the_sheet_and_undo_separately() {
    use dna_grid::printing::{cancel, set_orientation, set_paper};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:L30".into()));
    set(&page, "page.percent", Value::Text("90".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let plan = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan
    };
    let original = plan();
    assert_eq!((original.paper_width, original.paper_height), (816., 1056.));
    assert_eq!(original.pages.len(), 2);
    assert!(set_orientation(session, "landscape").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    assert!(set_paper(session, "999").is_err());
    assert!(set_orientation(session, "sideways").is_err());
    set_paper(session, "1").unwrap();
    set_orientation(session, "portrait").unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_orientation(session, "landscape").unwrap();
    page.settle();
    let wide = plan();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!((wide.paper_width, wide.paper_height), (1056., 816.));
    assert_eq!(wide.pages.len(), 1);
    set_paper(session, "5").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 2);
    let legal = plan();
    assert_eq!((legal.paper_width, legal.paper_height), (1344., 816.));
    assert_eq!(legal.scale, 0.9);
    assert!(cancel(session));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.choice("page.orientation"), Some("landscape"));
    assert_eq!(opened.choice("page.paper"), Some("5"));
    assert_eq!(opened.text("sheet.area"), "$A$1:$L$30");
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan(), wide);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan(), original);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), wide);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), legal);
}

/// Native-only: uses Classic commands, Format Cells and an XLSX save and reopen.
#[test]
fn classic_merge_shared_sides_update_both_complete_merges_in_one_edit() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "West");
    enter(&page, 2, 4, "=6*7");
    enter(&page, 4, 2, "South");
    let merge = |start, end| {
        let area = select(&page, start, end);
        key_tip(&page, &["h", "m", "m"]);
        area
    };
    let east = merge((2, 4), (3, 5));
    let south = merge((4, 2), (5, 3));
    let west = merge((2, 2), (3, 3));
    let check = |line| {
        let edge = Some(EdgeStroke { line, color: FormatColor::Automatic });
        let sides = format_of(&page, west).common.borders;
        assert_eq!([sides.right, sides.bottom], [edge; 2]);
        let right = format_of(&page, east).common.borders;
        let below = format_of(&page, south).common.borders;
        assert_eq!([right.left, below.top], [edge; 2]);
        assert_eq!([right.right, below.bottom], [Some(EdgeStroke::NONE); 2]);
        assert_eq!(geometry(&page).merges.len(), 3);
        assert_eq!(page.shown(west.0), "West");
        assert_eq!(page.shown(east.0), "42");
        assert_eq!(page.shown(south.0), "South");
    };
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    check(BorderLine::Thin);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(BorderLine::None);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(BorderLine::Thin);
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    dialog::press(session, "border.preset-none");
    dialog::accept(session).unwrap();
    page.settle();
    check(BorderLine::None);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(BorderLine::Thin);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Shared.xlsx".into(), bytes);
    page.settle();
    check(BorderLine::Thin);
}

/// Native-only: uses the Classic preview commands, Page Setup and an XLSX save and reopen.
#[test]
fn page_setup_preview_gridlines_and_headings_repaginate_and_undo_separately() {
    use dna_grid::printing::{cancel, set_gridlines, set_headings};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    // As many rows as one page holds in Aptos Narrow; the headings push the last to a second page.
    set(&page, "sheet.area", Value::Text("A1:F44".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let check = |gridlines, headings, pages| {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let doc = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(doc.settings.print_gridlines(), gridlines);
        assert_eq!(doc.settings.flag("printOptions", "headings", false), headings);
        assert_eq!(doc.plan.pages.len(), pages);
        for printed in &doc.plan.pages {
            let first = &printed.regions[0];
            assert_eq!((first.x > 0., first.y > 0.), (headings, headings));
        }
    };
    check(false, false, 1);
    assert!(set_gridlines(session, true).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    set_headings(session, false).unwrap();
    set_gridlines(session, false).unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_gridlines(session, true).unwrap();
    page.settle();
    check(true, false, 1);
    set_headings(session, true).unwrap();
    page.settle();
    check(true, true, 2);
    assert!(cancel(session));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.flag("sheet.gridlines"), Some(true));
    assert_eq!(opened.flag("sheet.headings"), Some(true));
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(true, false, 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(false, false, 1);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(true, true, 2);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Headings.xlsx".into(), bytes);
    page.settle();
    check(true, true, 2);
}

/// Native-only: uses Classic commands and the workbook service.
#[test]
fn classic_merge_does_not_apply_partial_shared_borders_from_either_side() {
    let page = Page::open();
    let session = page.session;
    let left = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (2, 4), (4, 5));
    key_tip(&page, &["h", "m", "m"]);
    let before = session.stamp().unwrap().model;
    for area in [right, left] {
        select(&page, (area.0.2, area.0.3), (area.1.2, area.1.3));
        assert!(page.press("Ctrl+Shift+&", Focus::Stage));
        assert_eq!(session.stamp().unwrap().model, before);
        assert_eq!(format_of(&page, left).common.borders.right, Some(EdgeStroke::NONE));
        assert_eq!(format_of(&page, right).common.borders.left, Some(EdgeStroke::NONE));
    }
}

/// Native-only: uses Classic Merge Across, Format Cells and workbook history.
#[test]
fn classic_merge_across_shares_matching_edges_row_by_row() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 4, "=6*7");
    enter(&page, 3, 4, "East");
    let right = select(&page, (2, 4), (3, 5));
    key_tip(&page, &["h", "m", "a"]);
    let left = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "a"]);
    let check = |line| {
        let edge = Some(EdgeStroke { line, color: FormatColor::Automatic });
        let west = format_of(&page, left).common.borders;
        let east = format_of(&page, right).common.borders;
        assert_eq!([west.right, east.left], [edge; 2]);
        assert_eq!([west.inside_horizontal, east.inside_horizontal, east.right], [Some(EdgeStroke::NONE); 3]);
        assert_eq!(geometry(&page).merges.len(), 4);
        assert_eq!(page.shown(right.0), "42");
        assert_eq!(page.shown(page.at(3, 4)), "East");
    };
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    check(BorderLine::Thin);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(BorderLine::None);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(BorderLine::Thin);
    select(&page, (2, 4), (3, 5));
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    dialog::press(session, "border.preset-none");
    dialog::accept(session).unwrap();
    page.settle();
    check(BorderLine::None);
    assert_eq!(format_of(&page, left).common.borders.top.unwrap().line, BorderLine::Thin);
}

/// Native-only: uses the Classic preview commands, workbook history and XLSX.
#[test]
fn page_setup_preview_centers_each_scaled_page_between_its_margins() {
    use dna_grid::printing::{cancel, center_horizontally, center_vertically};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for (field, value) in [
        ("sheet.area", "A1:B3"), ("breaks.rows", "3"), ("page.percent", "75"),
        ("margins.left", "1"), ("margins.top", "1.25"),
        ("margins.right", "0.5"), ("margins.bottom", "0.75"),
    ] {
        set(&page, field, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let check = |horizontal, vertical| {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let plan = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan;
        assert_eq!(plan.pages.len(), 2);
        assert_eq!(plan.scale, 0.75);
        assert_eq!(plan.margins[..4], [96., 48., 120., 72.]);
        assert!(plan.pages[0].height > plan.pages[1].height);
        for body in plan.pages {
            let left = body.offset_x - 96.;
            let top = body.offset_y - 120.;
            let right = plan.paper_width - 48. - body.offset_x - body.width * plan.scale;
            let bottom = plan.paper_height - 72. - body.offset_y - body.height * plan.scale;
            assert_eq!(left, if horizontal { right } else { 0. });
            assert_eq!(top, if vertical { bottom } else { 0. });
        }
    };
    check(false, false);
    assert!(center_horizontally(session, true).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    center_vertically(session, false).unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    center_horizontally(session, true).unwrap();
    page.settle();
    check(true, false);
    center_vertically(session, true).unwrap();
    page.settle();
    check(true, true);
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(true, false);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(false, false);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(true, true);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Centered.xlsx".into(), bytes);
    page.settle();
    check(true, true);
}

/// Native-only: uses the Classic dialog, workbook history and XLSX.
#[test]
fn classic_merge_format_cells_outlines_a_new_merge_beside_an_existing_one() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    enter(&page, 3, 3, "Discard");
    enter(&page, 2, 4, "East");
    let east = select(&page, (2, 4), (3, 5));
    key_tip(&page, &["h", "m", "m"]);
    let west = select(&page, (2, 2), (3, 3));
    let check = |merged| {
        let line = if merged { BorderLine::Double } else { BorderLine::None };
        let stroke = Some(EdgeStroke { line, color: FormatColor::Automatic });
        let borders = format_of(&page, west).common.borders;
        assert_eq!([borders.top, borders.right, borders.bottom, borders.left], [stroke; 4]);
        assert_eq!(format_of(&page, east).common.borders.left, stroke);
        assert_eq!(geometry(&page).merges, if merged { vec![west, east] } else { vec![east] });
        assert_eq!(page.shown(west.0), "42");
        assert_eq!(page.shown(east.0), "East");
        if !merged {
            assert_eq!(page.shown(west.1), "Discard");
        }
    };
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "alignment");
    set(&page, "align.merge", Value::Flag(Some(true)));
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("double".into())));
    dialog::press(session, "border.preset-outline");
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(dialog::open(session), Some("merge-warning"));
    check(false);
    dialog::accept(session).unwrap();
    page.settle();
    check(true);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(false);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(true);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Neighbours.xlsx".into(), bytes);
    page.settle();
    check(true);
}

/// Native-only: uses Classic preview, Page Setup, workbook history and XLSX.
#[test]
fn page_setup_preview_changes_order_without_moving_breaks_or_renumbering() {
    use dna_grid::printing::{cancel, set_page_order};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for (field, value) in [
        ("sheet.area", "A1:D6"), ("breaks.rows", "4"), ("breaks.columns", "3"), ("page.first", "8"),
    ] {
        set(&page, field, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let check = |across| {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let plan = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan;
        let area = |r, c| Area(page.at(r, c), page.at(r + 2, c + 1));
        let mut expected = [area(1, 1), area(4, 1), area(1, 3), area(4, 3)];
        if across {
            expected.swap(1, 2);
        }
        assert_eq!(plan.page_count(), 4);
        for (i, body) in expected.into_iter().enumerate() {
            assert_eq!(plan.pages[i].body, body);
            assert_eq!(plan.page_number(i), 8 + i as u32);
        }
    };
    check(false);
    assert!(set_page_order(session, "over").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    assert!(set_page_order(session, "other").is_err());
    set_page_order(session, "down").unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_page_order(session, "over").unwrap();
    page.settle();
    check(true);
    assert!(cancel(session));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.choice("sheet.order"), Some("over"));
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(false);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(true);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Order.xlsx".into(), bytes);
    page.settle();
    check(true);
    assert!(page.press("Ctrl+P", Focus::Stage));
    set_page_order(session, "down").unwrap();
    page.settle();
    check(false);
}

/// Native-only: uses Classic Merge Across and Format Cells.
#[test]
fn classic_merge_format_cells_checks_the_new_side_after_absorbing_shorter_merges() {
    let page = Page::open();
    let session = page.session;
    for column in [2, 4] {
        select(&page, (2, column), (3, column + 1));
        key_tip(&page, &["h", "m", "a"]);
    }
    let before = geometry(&page).merges;
    assert_eq!(before.len(), 4);
    let west = select(&page, (2, 2), (3, 3));
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "alignment");
    set(&page, "align.merge", Value::Flag(Some(true)));
    dialog::show(session, "border");
    dialog::press(session, "border.preset-outline");
    dialog::accept(session).unwrap();
    page.settle();
    // Joining the two west rows would leave one long edge facing two short ones.
    assert_eq!(session.stamp().unwrap().model, revision);
    assert_eq!(geometry(&page).merges, before);
    assert_eq!(format_of(&page, west).common.borders.right, Some(EdgeStroke::NONE));
}

/// Native-only: drives Classic selection changes through the shell's workbook service.
#[test]
fn classic_merge_extends_from_the_left_and_top_of_a_merged_anchor_to_a_data_edge() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 4, 4, "=6*7");
    enter(&page, 5, 2, "West");
    enter(&page, 2, 6, "North");
    let merged = select(&page, (4, 4), (5, 6));
    key_tip(&page, &["h", "m", "c"]);
    for (step, extend, first) in [
        ("Shift+ArrowLeft", "Ctrl+Shift+ArrowLeft", page.at(4, 2)),
        ("Shift+ArrowUp", "Ctrl+Shift+ArrowUp", page.at(2, 4)),
    ] {
        assert!(page.press(step, Focus::Stage));
        assert!(page.press(extend, Focus::Stage));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![Area(first, merged.1)],
        });
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.entry(), "=6*7");
        assert!(page.press("Shift+Backspace", Focus::Stage));
    }
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    assert_eq!(page.shown(merged.0), "42");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges, [merged]);
}

/// Native-only: uses the Classic print commands and reopens the workbook through the shell.
#[test]
fn page_setup_preview_changes_printed_errors_without_changing_the_formula() {
    use dna_grid::printing::{cancel, set_errors};
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "=1/0");
    let check = |code| {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let doc = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(doc.settings.get("pageSetup", "errors").unwrap_or("displayed"), code);
        assert_eq!(doc.plan.page_count(), 1);
        assert_eq!(page.shown(page.at(1, 1)), "#DIV/0!");
        assert_eq!(session.entry(), "=1/0");
    };
    check("displayed");
    assert!(set_errors(session, "blank").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    assert!(set_errors(session, "other").is_err());
    set_errors(session, "displayed").unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    for (id, code) in [("blank", "blank"), ("dashes", "dash"), ("na", "NA")] {
        set_errors(session, id).unwrap();
        page.settle();
        check(code);
    }
    assert!(cancel(session));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.choice("sheet.errors"), Some("na"));
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check("dash");
    assert!(page.press("Ctrl+y", Focus::Stage));
    check("NA");
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Errors.xlsx".into(), bytes);
    page.settle();
    check("NA");
    assert!(page.press("Ctrl+P", Focus::Stage));
    set_errors(session, "displayed").unwrap();
    page.settle();
    check("displayed");
}

/// Native-only: uses Classic keyboard navigation, Merge & Center and Undo.
#[test]
fn classic_merge_shrinks_past_merges_away_from_the_moving_corner() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 4, 4, "=6*7");
    for (first, last) in [
        ((4, 6), (4, 8)), ((4, 1), (4, 3)),
        ((6, 4), (8, 4)), ((1, 4), (3, 4)),
    ] {
        select(&page, first, last);
        key_tip(&page, &["h", "m", "c"]);
    }
    let merged = select(&page, (4, 4), (5, 5));
    key_tip(&page, &["h", "m", "c"]);
    let check = |area| {
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![area],
        });
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.entry(), "=6*7");
    };
    for (extend, shrink, area) in [
        ("Shift+ArrowRight", "Shift+ArrowLeft", Area(merged.0, page.at(5, 8))),
        ("Shift+ArrowLeft", "Shift+ArrowRight", Area(page.at(4, 1), merged.1)),
        ("Shift+ArrowDown", "Shift+ArrowUp", Area(merged.0, page.at(8, 5))),
        ("Shift+ArrowUp", "Shift+ArrowDown", Area(page.at(1, 4), merged.1)),
    ] {
        assert!(page.press(extend, Focus::Stage));
        check(area);
        assert!(page.press(shrink, Focus::Stage));
        check(merged);
    }
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges.len(), 4);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&merged));
}

/// Native-only: uses Classic preview, Page Setup, history and an XLSX save and reopen.
#[test]
fn page_setup_preview_switches_black_and_white_and_draft_independently() {
    use dna_grid::printing::{cancel, set_black_and_white, set_draft_quality};
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "=6*7");
    let check = |mono, draft| {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        let doc = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(doc.settings.flag("pageSetup", "blackAndWhite", false), mono);
        assert_eq!(doc.settings.flag("pageSetup", "draft", false), draft);
        assert_eq!(doc.plan.page_count(), 1);
        assert_eq!(page.shown(page.at(1, 1)), "42");
    };
    assert!(set_draft_quality(session, true).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    set_black_and_white(session, false).unwrap();
    set_draft_quality(session, false).unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_black_and_white(session, true).unwrap();
    page.settle();
    check(true, false);
    set_draft_quality(session, true).unwrap();
    page.settle();
    check(true, true);
    assert!(cancel(session));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.flag("sheet.black-white"), Some(true));
    assert_eq!(opened.flag("sheet.draft"), Some(true));
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(true, false);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(false, false);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(true, true);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Draft.xlsx".into(), bytes);
    page.settle();
    check(true, true);
    assert!(page.press("Ctrl+P", Focus::Stage));
    set_black_and_white(session, false).unwrap();
    page.settle();
    check(false, true);
    set_draft_quality(session, false).unwrap();
    page.settle();
    check(false, false);
}

/// Native-only: uses Classic Merge Cells and keyboard navigation across staggered rows.
#[test]
fn classic_merge_shrinks_across_overlapping_column_spans_without_skipping_a_gap() {
    let page = Page::open();
    for (first, last) in [((2, 4), (2, 6)), ((3, 6), (3, 8)), ((2, 2), (4, 2))] {
        select(&page, first, last);
        key_tip(&page, &["h", "m", "m"]);
    }
    let check = |col| assert_eq!(page.session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![Area(page.at(2, 2), page.at(4, col))],
    });
    check(2);
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    check(3);
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    check(8);
    assert!(page.press("Shift+ArrowLeft", Focus::Stage));
    check(3);
    assert!(page.press("Shift+ArrowLeft", Focus::Stage));
    check(2);
}

/// Native-only: uses Classic Add to Selection and the workbook command table.
#[test]
fn classic_merge_extends_the_added_range_from_its_expanded_edge() {
    let page = Page::open();
    enter(&page, 2, 2, "=6*7");
    for (first, last) in [((3, 4), (3, 6)), ((2, 2), (4, 2))] {
        select(&page, first, last);
        key_tip(&page, &["h", "m", "m"]);
    }
    let original = select(&page, (2, 1), (2, 1));
    let session = page.session;
    let before = session.stamp().unwrap().model;
    assert!(page.press("Shift+F8", Focus::Stage));
    for (chord, col) in [
        ("ArrowRight", 2), ("Shift+ArrowRight", 3), ("Shift+ArrowRight", 6),
        ("Shift+ArrowRight", 7), ("Shift+ArrowLeft", 6), ("Shift+ArrowLeft", 3),
        ("Shift+ArrowLeft", 2),
    ] {
        assert!(page.press(chord, Focus::Stage));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![original, Area(page.at(2, 2), page.at(4, col))],
        }, "{chord} to column {col}");
        assert_eq!(session.active(), Some(page.at(2, 2)));
        assert_eq!(session.entry(), "=6*7");
    }
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before);
    assert!(page.press("Shift+Backspace", Focus::Stage));
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, vec![Area(page.at(3, 4), page.at(3, 6))]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges.len(), 2);
}

/// Native-only: uses Classic preview, worksheet review notes, history and XLSX reopen.
#[test]
fn page_setup_preview_adds_and_removes_note_pages_for_the_selection() {
    use calc_host::{ReviewAction, SkinIntent, WorkbookCommand};
    use dna_grid::printing::{SELECTION, cancel, set_notes_at_end};
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "Plan");
    enter(&page, 2, 1, "Other");
    for (row, text) in [(1, "Approved"), (2, "Deferred")] {
        let receipt = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            book.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
                at: page.at(row, 1).cell().unwrap(),
                revision: book.host().revision().get(),
                action: ReviewAction::Create {
                    parent: None, threaded: false, author: "Reviewer".into(),
                    text: text.into(), timestamp: "2026-12-14T00:00:00Z".into(),
                },
            }))
        });
        assert!(receipt.accepted(), "{receipt:?}");
        page.settle();
    }
    let area = select(&page, (1, 1), (1, 2));
    let check = |enabled| {
        let request = query::PrintSelectionOf { sheet: page.sheet, areas: vec![area] };
        let doc = query::PrintSelectionOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
        assert_eq!(doc.plan.pages.len(), 1);
        assert_eq!(doc.plan.pages[0].body, area);
        if enabled {
            assert_eq!(doc.plan.page_count(), 2);
            assert_eq!(doc.plan.note_pages, [vec![area.0]]);
            assert_eq!(doc.notes, ["Approved"]);
        } else {
            assert_eq!(doc.plan.page_count(), 1);
            assert!(doc.notes.is_empty());
        }
    };
    assert!(set_notes_at_end(session, true).is_err());
    session.command(SELECTION).unwrap();
    page.settle();
    let before = session.stamp().unwrap().model;
    set_notes_at_end(session, false).unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_notes_at_end(session, true).unwrap();
    page.settle();
    check(true);
    set_notes_at_end(session, false).unwrap();
    page.settle();
    check(false);
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(true);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(false);
    assert!(page.press("Ctrl+z", Focus::Stage));
    let opened = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(opened.choice("sheet.comments"), Some("at-end"));
    assert!(dialog::close(session));
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Notes.xlsx".into(), bytes);
    page.settle();
    check(true);
    let request = query::PrintPreviewOf { sheet: page.sheet };
    let doc = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
    assert_eq!(doc.notes, ["Approved", "Deferred"]);
}

/// Native-only: uses the Classic command table, Merge & Center and workbook history.
#[test]
fn classic_merge_shift_home_includes_whole_merges_at_both_ends_of_the_row() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 1, "West");
    enter(&page, 3, 5, "=6*7");
    let left = select(&page, (2, 1), (3, 2));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (3, 5), (4, 6));
    key_tip(&page, &["h", "m", "c"]);
    let before = session.stamp().unwrap().model;
    for keys in [&["Shift+Home"][..], &["F8", "Home", "Escape"]] {
        for chord in keys {
            assert!(page.press(chord, Focus::Stage), "{chord}");
        }
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![Area(left.0, right.1)],
        });
        assert_eq!(session.active(), Some(right.0));
        assert_eq!(session.entry(), "=6*7");
        assert!(page.press("Shift+Backspace", Focus::Stage));
    }
    assert_eq!(session.stamp().unwrap().model, before);
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, [left]);
    assert_eq!(page.shown(left.0), "West");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&right));
}

/// Native-only: uses Classic preview, manual breaks, history and an XLSX save and reopen.
#[test]
fn page_setup_preview_adjusts_the_print_percentage_independently_of_fit_mode() {
    use dna_grid::printing::{cancel, set_print_percentage, set_scaling};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:F12".into()));
    set(&page, "breaks.rows", Value::Text("7".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let plan = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan
    };
    assert!(set_print_percentage(session, "75").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    set_scaling(session, "sheet").unwrap();
    page.settle();
    assert_eq!(plan().pages.len(), 1);
    let fitted = session.stamp().unwrap().model;
    for invalid in ["", "9", "401", "75.5", "80%"] {
        assert!(set_print_percentage(session, invalid).is_err());
    }
    assert_eq!(session.stamp().unwrap().model, fitted);
    set_print_percentage(session, "100").unwrap();
    page.settle();
    assert_eq!(plan().scale, 1.);
    assert_eq!(plan().breaks.rows, [(7, true)]);
    set_print_percentage(session, "75").unwrap();
    page.settle();
    let adjusted = plan();
    assert_eq!(adjusted.scale, 0.75);
    assert_eq!(adjusted.pages.len(), 2);
    assert_eq!(adjusted.breaks.rows, [(7, true)]);
    let revision = session.stamp().unwrap().model;
    set_print_percentage(session, " 75 ").unwrap();
    assert_eq!(session.stamp().unwrap().model, revision);
    assert!(cancel(session));
    let state = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(state.choice("page.scaling"), Some("adjust"));
    assert_eq!(state.text("page.percent"), "75");
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan().scale, 1.);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), adjusted);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Scale.xlsx".into(), bytes);
    page.settle();
    assert_eq!(plan(), adjusted);
}

/// Native-only: uses Classic worksheet navigation, Merge & Center and Undo.
#[test]
fn classic_merge_shift_home_keeps_the_vertical_extension_and_reaches_the_far_merge() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 4, 5, "=6*7");
    let above = select(&page, (2, 1), (3, 2));
    key_tip(&page, &["h", "m", "m"]);
    let below = select(&page, (6, 1), (7, 2));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (4, 5), (5, 6));
    key_tip(&page, &["h", "m", "c"]);
    let before = session.stamp().unwrap().model;
    for (step, expected) in [
        ("Shift+ArrowUp", Area(above.0, right.1)),
        ("Shift+ArrowDown", Area(page.at(4, 1), page.at(7, 6))),
    ] {
        assert!(page.press(step, Focus::Stage));
        assert!(page.press("Shift+Home", Focus::Stage));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![expected],
        }, "{step}");
        assert_eq!(session.active(), Some(right.0));
        assert_eq!(session.entry(), "=6*7");
        assert!(page.press("Shift+Backspace", Focus::Stage));
    }
    assert_eq!(session.stamp().unwrap().model, before);
    key_tip(&page, &["h", "m", "c"]);
    let merges = geometry(&page).merges;
    assert_eq!(merges.len(), 2);
    assert!(merges.contains(&above) && merges.contains(&below));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&right));
}

/// Native-only: uses Classic preview, Page Setup, history and an XLSX save and reopen.
#[test]
fn page_setup_preview_fits_custom_page_counts_and_leaves_blank_axes_free() {
    use dna_grid::printing::{cancel, set_print_fit, set_scaling};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:X30".into()));
    set(&page, "breaks.columns", Value::Text("3".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let plan = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan
    };
    let original = plan();
    assert!(original.breaks.columns.contains(&(3, true)));
    assert!(set_print_fit(session, "2", "1").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    for invalid in ["0", "-1", "1.5", "201", "32768", "x"] {
        assert!(set_print_fit(session, invalid, "1").is_err());
        assert!(set_print_fit(session, "1", invalid).is_err());
    }
    assert_eq!(session.stamp().unwrap().model, before);
    set_print_fit(session, "2", "1").unwrap();
    page.settle();
    let fitted = plan();
    assert_eq!(fitted.pages.len(), 2);
    assert!(fitted.scale < 1.);
    assert_eq!(fitted.breaks.columns.len(), 1);
    assert!(!fitted.breaks.columns[0].1);
    let revision = session.stamp().unwrap().model;
    set_print_fit(session, " 2 ", "1").unwrap();
    assert_eq!(session.stamp().unwrap().model, revision);
    set_print_fit(session, "", "1").unwrap();
    page.settle();
    assert_eq!(plan().scale, 1.);
    assert!(plan().pages.len() > 2);
    let revision = session.stamp().unwrap().model;
    set_scaling(session, "rows").unwrap();
    assert_eq!(session.stamp().unwrap().model, revision);
    set_print_fit(session, "2", "").unwrap();
    page.settle();
    assert_eq!(plan(), fitted);
    assert!(cancel(session));
    let state = open(&page, dna_kit::dialogs::page_setup::OPEN);
    assert_eq!(state.choice("page.scaling"), Some("fit"));
    assert_eq!((state.text("page.wide"), state.text("page.tall")), ("2", ""));
    assert!(dialog::close(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan().scale, 1.);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), fitted);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Fit.xlsx".into(), bytes);
    page.settle();
    assert_eq!(plan(), fitted);
    assert!(page.press("Ctrl+P", Focus::Stage));
    set_scaling(session, "none").unwrap();
    page.settle();
    assert_eq!(plan(), original);
}

/// Native-only: uses Classic Add to Selection and the workbook command table.
#[test]
fn classic_merge_add_selection_home_keeps_the_previous_range_and_the_free_corner() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 4, 5, "=6*7");
    let left = select(&page, (2, 1), (3, 2));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (4, 5), (5, 6));
    key_tip(&page, &["h", "m", "c"]);
    let previous = select(&page, (4, 7), (4, 7));
    let before = session.stamp().unwrap().model;
    let check = |active, area| {
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![previous, area],
        });
        assert_eq!(session.active(), Some(active));
    };
    for key in ["Shift+F8", "ArrowLeft", "Shift+ArrowUp", "Shift+Home"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    check(right.0, Area(left.0, right.1));
    assert_eq!(session.entry(), "=6*7");
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    check(right.0, Area(page.at(2, 3), right.1));
    assert!(page.press("Home", Focus::Stage));
    check(left.0, left);
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before);
    assert!(page.press("Shift+Backspace", Focus::Stage));
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, [right]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&left));
}

/// Native-only: uses Classic Add to Selection and the frozen worksheet view.
#[test]
fn classic_merge_add_selection_ctrl_home_uses_the_unfrozen_origin() {
    let page = Page::open();
    let session = page.session;
    let left = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    session.command("grid.freeze-panes").unwrap();
    page.settle();
    let layout = geometry(&page);
    assert_eq!((layout.frozen_rows, layout.frozen_columns), (1, 1));
    let right = select(&page, (5, 5), (6, 6));
    key_tip(&page, &["h", "m", "c"]);
    let previous = select(&page, (5, 7), (5, 7));
    for key in ["Shift+F8", "ArrowLeft", "Ctrl+Shift+Home"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, Area(left.0, right.1)],
    });
    assert_eq!(session.active(), Some(right.0));
    assert!(page.press("Ctrl+Home", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, left],
    });
    assert_eq!(session.active(), Some(left.0));
}

/// Native-only: uses Classic print preview, history and an XLSX save and reopen.
#[test]
fn page_setup_preview_applies_six_margins_together_and_checks_the_paper_size() {
    use dna_grid::printing::{cancel, set_print_margins};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:J30".into()));
    set(&page, "margins.header", Value::Text("0.3125".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let plan = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.plan
    };
    let original = plan();
    assert_eq!(original.pages.len(), 2);
    let custom = [" 0.375 ", "0.25", "1.25", "0.75", "0.3125", "0.25"];
    assert!(set_print_margins(session, custom).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    for (index, invalid) in [(0, "8.25"), (1, "9"), (2, "11"), (3, "10"), (4, "-1"), (5, "101"), (4, "NaN"), (5, "")] {
        let mut fields = custom;
        fields[index] = invalid;
        assert!(set_print_margins(session, fields).is_err());
        assert_eq!(session.stamp().unwrap().model, before);
    }
    // Sides of 0.6875 still leave column J on a second page at the
    // workbook's printer metrics. The narrower pair fits all ten columns.
    set_print_margins(session, ["0.6875", "0.6875", "1.25", "0.75", "0.3125", "0.25"]).unwrap();
    page.settle();
    let wide = plan();
    assert_eq!(wide.pages.len(), 2);
    assert_eq!(wide.breaks.columns, [(10, false)]);
    assert_eq!(wide.margins, [66., 66., 120., 72., 30., 24.]);
    set_print_margins(session, custom).unwrap();
    page.settle();
    let adjusted = plan();
    assert_eq!(adjusted.pages.len(), 1, "{adjusted:?}");
    assert_eq!(adjusted.margins, [36., 24., 120., 72., 30., 24.]);
    let changed = session.stamp().unwrap().model;
    set_print_margins(session, custom).unwrap();
    assert_eq!(session.stamp().unwrap().model, changed);
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan(), wide);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(plan(), original);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), wide);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(plan(), adjusted);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Margins.xlsx".into(), bytes);
    page.settle();
    assert_eq!(plan(), adjusted);
}

/// Native-only: uses Classic Add to Selection and the workbook command table.
#[test]
fn classic_merge_add_selection_ctrl_end_targets_the_last_used_merge() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 5, 5, "=6*7");
    let left = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (5, 5), (6, 6));
    key_tip(&page, &["h", "m", "c"]);
    let previous = select(&page, (2, 1), (2, 1));
    let before = session.stamp().unwrap().model;
    for key in ["Shift+F8", "ArrowRight", "Ctrl+Shift+End"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, Area(left.0, right.1)],
    });
    assert_eq!(session.active(), Some(left.0));
    assert!(page.press("Ctrl+End", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, right],
    });
    assert_eq!(session.active(), Some(right.0));
    assert_eq!(session.entry(), "=6*7");
    assert!(page.press("Escape", Focus::Stage));
    assert!(page.press("Shift+Backspace", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before);
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, [left]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&right));
}

/// Native-only: uses Classic preview, history and an XLSX save and reopen.
#[test]
fn page_setup_preview_renumbers_without_changing_breaks_or_header_sections() {
    use dna_grid::printing::{cancel, set_print_numbering};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for flag in ["hf.first", "hf.odd-even"] {
        set(&page, flag, Value::Flag(Some(true)));
    }
    for (id, value) in [
        ("first-header.left", "Cover &P"), ("even-header.center", "Even &P"),
        ("header.right", "Report &P"), ("footer.center", "&P of &N"),
        ("sheet.area", "A1:B6"), ("breaks.rows", "3,5"), ("page.percent", "75"),
    ] {
        set(&page, id, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let print = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let original = print();
    assert_eq!(original.plan.page_count(), 3);
    assert_eq!(original.plan.scale, 0.75);
    assert!(set_print_numbering(session, "8", false, false).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    for invalid in ["-1", "1.5", "2147483648", "one"] {
        assert!(set_print_numbering(session, invalid, false, false).is_err());
        assert_eq!(session.stamp().unwrap().model, before);
    }
    set_print_numbering(session, " auto ", true, true).unwrap();
    assert_eq!(session.stamp().unwrap().model, before);
    set_print_numbering(session, " 8 ", false, false).unwrap();
    page.settle();
    let changed = print();
    let check = |doc: &calc_skin::WorksheetPrint| {
        assert_eq!(doc.plan.breaks, original.plan.breaks);
        assert_eq!(doc.plan.page_count(), 3);
        assert_eq!(doc.settings.headers, original.settings.headers);
        for name in ["alignWithMargins", "scaleWithDoc"] {
            assert!(!doc.settings.flag("headerFooter", name, true));
        }
        for (i, header) in ["&LCover &P", "&CEven &P", "&RReport &P"].into_iter().enumerate() {
            let number = doc.plan.page_number(i);
            assert_eq!(number, 8 + i as u32);
            assert_eq!(calc_skin::print::page_header(&doc.settings, i, number, false), header);
        }
    };
    check(&changed);
    let stamp = session.stamp().unwrap().model;
    set_print_numbering(session, "08", false, false).unwrap();
    assert_eq!(session.stamp().unwrap().model, stamp);
    set_print_numbering(session, "", true, false).unwrap();
    page.settle();
    let auto = print();
    assert_eq!(auto.plan, original.plan);
    assert!(auto.settings.flag("headerFooter", "scaleWithDoc", false));
    assert!(!auto.settings.flag("headerFooter", "alignWithMargins", true));
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(&print());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(print().settings, original.settings);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(&print());
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Numbering.xlsx".into(), bytes);
    page.settle();
    check(&print());
}

/// Native-only: delays delivery of the Last Cell reply on the shell packet carrier.
#[test]
fn classic_merge_add_selection_ctrl_end_on_an_empty_sheet_respects_escape() {
    let page = Page::open();
    let session = page.session;
    let origin = select(&page, (1, 1), (2, 2));
    key_tip(&page, &["h", "m", "m"]);
    let previous = select(&page, (5, 7), (5, 7));
    assert!(page.press("Shift+F8", Focus::Stage));
    assert!(session.key(&key("End", false, true), Focus::Stage));
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.active(), Some(previous.0));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous],
    });
    for key in ["Shift+F8", "End", "Home"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.active(), Some(origin.0));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, origin],
    });
}

/// Native-only: uses Classic commands and delays delivery on the shell packet carrier.
#[test]
fn classic_merge_add_selection_data_edges_use_the_free_corner_and_active_anchor() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 3, 5, "Edge");
    enter(&page, 2, 7, "=6*7");
    let start = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    let edge = select(&page, (3, 5), (4, 6));
    key_tip(&page, &["h", "m", "m"]);
    let right = select(&page, (2, 7), (3, 8));
    key_tip(&page, &["h", "m", "c"]);
    let previous = select(&page, (2, 1), (2, 1));
    let before = session.stamp().unwrap().model;
    for key in ["Shift+F8", "ArrowRight", "Ctrl+Shift+ArrowRight"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    // C3 is opposite B2. Its next occupied cell E3 expands the selection to F4.
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, Area(start.0, edge.1)],
    });
    assert_eq!(session.active(), Some(start.0));
    for key in ["End", "ArrowRight"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet, areas: vec![previous, right],
    });
    assert_eq!(session.active(), Some(right.0));
    assert_eq!(session.entry(), "=6*7");
    assert!(session.key(&key("ArrowLeft", false, true), Focus::Stage));
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.active(), Some(right.0));
    assert!(page.press("Shift+Backspace", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before);
    key_tip(&page, &["h", "m", "c"]);
    assert_eq!(geometry(&page).merges, [start, edge]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(geometry(&page).merges.contains(&right));
}

/// Native-only: uses Classic preview and the workbook save and reopen route.
#[test]
fn page_setup_preview_edits_first_even_and_normal_headers_and_footers_in_one_step() {
    use dna_grid::printing::{cancel, set_print_headers};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for (id, value) in [
        ("sheet.area", "A1:B6"), ("breaks.rows", "3,5"), ("header.center", "Original"),
        ("first-header.left", "Cover"), ("even-footer.right", "Back"),
    ] {
        set(&page, id, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let print = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let original = print();
    let fields = ["&LWest && East", "&R&P / &N", "&LCover", "&CStart", "&CEven", "&RBack"];
    assert!(set_print_headers(session, fields, true, true).is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    for invalid in ["&Q", "&\"unfinished", &"📄".repeat(128)] {
        let mut bad = fields;
        bad[5] = invalid;
        assert!(set_print_headers(session, bad, true, true).is_err());
        assert_eq!(session.stamp().unwrap().model, before);
    }
    set_print_headers(session, fields, true, true).unwrap();
    page.settle();
    let check = |doc: &calc_skin::WorksheetPrint| {
        assert_eq!(doc.plan, original.plan);
        assert_eq!(doc.plan.page_count(), 3);
        for (index, pair) in [2, 4, 0].into_iter().enumerate() {
            for footer in [false, true] {
                assert_eq!(
                    calc_skin::print::page_header(&doc.settings, index, doc.plan.page_number(index), footer),
                    fields[pair + usize::from(footer)]
                );
            }
        }
    };
    check(&print());
    let changed = session.stamp().unwrap().model;
    set_print_headers(session, fields, true, true).unwrap();
    assert_eq!(session.stamp().unwrap().model, changed);
    let mut cleared = fields;
    cleared[1] = "";
    set_print_headers(session, cleared, false, false).unwrap();
    page.settle();
    let doc = print();
    assert_eq!(doc.settings.headers["firstHeader"], "&LCover");
    assert_eq!(doc.settings.headers["evenFooter"], "&RBack");
    for i in 0..3 {
        assert_eq!(calc_skin::print::page_header(&doc.settings, i, 1, false), fields[0]);
        assert_eq!(calc_skin::print::page_header(&doc.settings, i, 1, true), "");
    }
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(&print());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(print().settings, original.settings);
    assert!(page.press("Ctrl+y", Focus::Stage));
    check(&print());
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Headers.xlsx".into(), bytes);
    page.settle();
    check(&print());
}

/// Native-only: uses Classic Add to Selection, merge commands and history.
#[test]
fn classic_merge_added_range_turns_from_the_anchor_after_entering_a_covered_corner() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "=6*7");
    let merged = select(&page, (2, 2), (3, 4));
    key_tip(&page, &["h", "m", "c"]);
    for (from, into, turn, target) in [
        ((3, 5), "ArrowLeft", "ArrowUp", page.at(1, 2)),
        ((4, 4), "ArrowUp", "ArrowLeft", page.at(2, 1)),
    ] {
        let previous = select(&page, from, from);
        let before = session.stamp().unwrap().model;
        assert!(page.press("Shift+F8", Focus::Stage));
        assert!(page.press(into, Focus::Stage));
        assert_eq!(session.active(), Some(merged.0));
        assert_eq!(session.entry(), "=6*7");
        assert!(page.press(turn, Focus::Stage));
        assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
            sheet: page.sheet, areas: vec![previous, Area(target, target)],
        });
        assert_eq!(session.active(), Some(target));
        let back = if turn == "ArrowUp" { "ArrowDown" } else { "ArrowRight" };
        assert!(page.press(back, Focus::Stage));
        assert_eq!(session.active(), Some(merged.0));
        assert!(page.press("Escape", Focus::Stage));
        assert_eq!(session.stamp().unwrap().model, before);
    }
    assert!(page.press("Shift+Backspace", Focus::Stage));
    key_tip(&page, &["h", "m", "c"]);
    assert!(geometry(&page).merges.is_empty());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(geometry(&page).merges, [merged]);
}

/// Native-only: uses Classic preview, workbook history and XLSX reopen.
#[test]
fn page_setup_preview_changes_both_manual_break_axes_and_preserves_them_under_fit() {
    use dna_grid::printing::{cancel, set_print_breaks, set_scaling};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    set(&page, "sheet.area", Value::Text("A1:D6".into()));
    set(&page, "sheet.rows", Value::Text("$1:$1".into()));
    dialog::accept(session).unwrap();
    page.settle();
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    assert!(set_print_breaks(session, "4", "3").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    let too_many = (2..=1028).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    for (rows, cols) in [("1", "3"), ("4", "16385"), ("1048577", ""), ("4", "C"), (&too_many, "")] {
        assert!(set_print_breaks(session, rows, cols).is_err());
    }
    assert_eq!(session.stamp().unwrap().model, before);
    set_print_breaks(session, "4, 4", "3").unwrap();
    page.settle();
    let changed = session.stamp().unwrap().model;
    assert_eq!(changed.0, before.0 + 1);
    let four = preview();
    assert_eq!(four.plan.breaks.rows, [(4, true)]);
    assert_eq!(four.plan.breaks.columns, [(3, true)]);
    assert_eq!(four.plan.page_count(), 4);
    assert_eq!(four.plan.pages[3].body, Area(page.at(4, 3), page.at(6, 4)));
    assert_eq!(four.plan.pages[3].regions[0].area, Area(page.at(1, 3), page.at(1, 4)));
    set_print_breaks(session, "4", "3; 3").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, changed);
    set_scaling(session, "sheet").unwrap();
    page.settle();
    set_print_breaks(session, "5, 3", "3").unwrap();
    page.settle();
    let fitted = preview();
    assert_eq!(fitted.plan.page_count(), 1);
    assert_eq!(fitted.settings.row_breaks.iter().map(|b| b.id).collect::<Vec<_>>(), [2, 4]);
    assert_eq!(fitted.settings.column_breaks, four.settings.column_breaks);
    set_scaling(session, "none").unwrap();
    page.settle();
    let six = preview();
    assert_eq!(six.plan.page_count(), 6);
    assert_eq!(six.plan.breaks.rows, [(3, true), (5, true)]);
    set_print_breaks(session, "", "").unwrap();
    page.settle();
    assert_eq!(preview().plan.page_count(), 1);
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().plan, six.plan);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(preview().plan.page_count(), 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Breaks.xlsx".into(), bytes);
    page.settle();
    assert_eq!(preview().plan, six.plan);
    let reopened = open(&page, dna_kit::dialogs::page_setup::PRINT_TITLES);
    assert_eq!(reopened.text("breaks.rows"), "3, 5");
    assert_eq!(reopened.text("breaks.columns"), "3");
    assert_eq!(reopened.text("sheet.rows"), "$1:$1");
}

/// Native-only: uses Classic preview, workbook history and XLSX reopen.
#[test]
fn page_setup_preview_repeats_title_bands_in_one_edit_and_keeps_them_under_fit() {
    use dna_grid::printing::{cancel, set_print_titles, set_scaling};
    let page = Page::open();
    let session = page.session;
    open(&page, dna_kit::dialogs::page_setup::OPEN);
    for (field, value) in [("sheet.area", "D4:F7"), ("breaks.rows", "6"), ("breaks.columns", "5")] {
        set(&page, field, Value::Text(value.into()));
    }
    dialog::accept(session).unwrap();
    page.settle();
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    assert!(set_print_titles(session, "1:2", "A:B").is_err());
    assert!(page.press("Ctrl+P", Focus::Stage));
    let before = session.stamp().unwrap().model;
    for (rows, cols) in [
        ("A:B", "1:2"), ("1:2,4:5", ""), ("0:2", ""), ("1:1048577", ""),
        ("1:1048576", ""), ("", "A:XFD"), ("", "XFE:XFE"), ("", "B1:B2"), ("", "C:A"),
    ] {
        assert!(set_print_titles(session, rows, cols).is_err(), "{rows} {cols}");
    }
    assert_eq!(session.stamp().unwrap().model, before);
    set_print_titles(session, " 1:2 ", "a:$b").unwrap();
    page.settle();
    let changed = session.stamp().unwrap().model;
    assert_eq!(changed.0, before.0 + 1);
    let four = preview();
    assert_eq!(four.print_titles, "$1:$2,$A:$B");
    assert_eq!(four.plan.page_count(), 4);
    assert_eq!(four.plan.pages[3].regions.iter().map(|r| r.area).collect::<Vec<_>>(), [
        Area(page.at(1, 1), page.at(2, 2)), Area(page.at(1, 5), page.at(2, 6)),
        Area(page.at(6, 1), page.at(7, 2)), Area(page.at(6, 5), page.at(7, 6)),
    ]);
    set_print_titles(session, "$1:$2", "A:B").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, changed);
    set_scaling(session, "sheet").unwrap();
    page.settle();
    assert_eq!(preview().plan.page_count(), 1);
    assert_eq!(preview().print_titles, four.print_titles);
    set_print_titles(session, "", "A:B").unwrap();
    page.settle();
    assert_eq!(preview().print_titles, "$A:$B");
    set_print_titles(session, "", "").unwrap();
    page.settle();
    assert!(preview().print_titles.is_empty());
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().print_titles, "$A:$B");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert!(preview().print_titles.is_empty());
    for _ in 0..3 {
        assert!(page.press("Ctrl+z", Focus::Stage));
    }
    assert_eq!(preview().plan, four.plan);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("PreviewTitles.xlsx".into(), bytes);
    page.settle();
    let reopened = preview();
    assert_eq!(reopened.print_titles, four.print_titles);
    assert_eq!(reopened.plan, four.plan);
}

/// Native-only: runs Classic preview against workbook history and saves and reopens XLSX.
#[test]
fn page_setup_preview_saves_only_the_previewed_selection_then_shows_the_sheet() {
    use dna_grid::printing::{SELECTION, cancel, edit_print_area};
    use dna_kit::dialogs::page_setup::PrintArea::{Add, Clear, Set};
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "West");
    enter(&page, 4, 3, "South");
    enter(&page, 6, 5, "=6*7");
    let read = || {
        let request = query::PageSetupOf { sheet: page.sheet };
        query::PageSetupOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body.print_area.unwrap()
    };
    let preview_selection = || {
        session.command(SELECTION).unwrap();
        page.settle();
    };
    select(&page, (2, 2), (3, 3));
    let before = session.stamp().unwrap().model;
    assert!(edit_print_area(session, Set).is_err());
    preview_selection();
    assert!(edit_print_area(session, Clear).is_err());
    select(&page, (4, 2), (4, 3));
    assert!(edit_print_area(session, Set).is_err());
    assert!(edit_print_area(session, Add).is_err());
    assert_eq!(session.stamp().unwrap().model, before);
    assert!(read().is_empty());
    assert!(cancel(session));
    select(&page, (2, 2), (3, 3));
    preview_selection();
    edit_print_area(session, Set).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(read(), "$B$2:$C$3");
    assert!(edit_print_area(session, Add).is_err());
    assert!(cancel(session));
    let first = select(&page, (4, 2), (4, 3));
    let second = Area(page.at(6, 5), page.at(7, 6));
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![first, second] };
    session.select(selection);
    page.settle();
    preview_selection();
    edit_print_area(session, Add).unwrap();
    page.settle();
    let combined = "$B$2:$C$4,$E$6:$F$7";
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 2);
    assert_eq!(read(), combined);
    let request = query::PrintPreviewOf { sheet: page.sheet };
    let preview = query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body;
    assert_eq!(preview.plan.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [Area(page.at(2, 2), first.1), second]);
    edit_print_area(session, Clear).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 3);
    assert!(read().is_empty());
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(read(), combined);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(read(), "$B$2:$C$3");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(read(), combined);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("PreviewAreas.xlsx".into(), bytes);
    page.settle();
    let reopened = open(&page, dna_kit::dialogs::page_setup::PRINT_TITLES);
    assert_eq!(reopened.text("sheet.area"), combined);
}

/// Native-only: runs Classic preview against workbook history and a saved XLSX.
#[test]
fn page_setup_preview_replaces_the_saved_print_area_without_changing_the_selection() {
    use dna_grid::printing::{SELECTION, cancel, set_print_area};
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 2, "North");
    enter(&page, 4, 4, "Outside");
    enter(&page, 6, 5, "=6*7");
    let selected = select(&page, (4, 4), (4, 4));
    let preview = || {
        let request = query::PrintPreviewOf { sheet: page.sheet };
        query::PrintPreviewOf::decode(page.port.ask(request.request(), page::BUDGET).unwrap()).unwrap().body
    };
    let before = session.stamp().unwrap().model;
    assert!(set_print_area(session, "B2").is_err());
    session.command(SELECTION).unwrap();
    page.settle();
    assert!(set_print_area(session, "B2").is_err());
    assert!(cancel(session));
    assert!(page.press("Ctrl+P", Focus::Stage));
    for invalid in ["A1,", "B2,,C4", "XFE1", "A1:2", "Other!B2", "A0:B1"] {
        assert!(set_print_area(session, invalid).is_err(), "{invalid}");
    }
    assert!(set_print_area(session, &["B2"; 129].join(",")).is_err());
    assert_eq!(session.stamp().unwrap().model, before);
    assert!(preview().print_area.is_empty());
    set_print_area(session, " =b2:$C$3, E6:F7 ").unwrap();
    page.settle();
    let saved = preview();
    assert_eq!(saved.print_area, "$B$2:$C$3,$E$6:$F$7");
    assert_eq!(saved.plan.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [
        Area(page.at(2, 2), page.at(3, 3)), Area(page.at(6, 5), page.at(7, 6)),
    ]);
    assert_eq!(session.active(), Some(selected.0));
    set_print_area(session, "B2:C3,E6:F7").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    set_print_area(session, "E6").unwrap();
    page.settle();
    assert_eq!(preview().print_area, "$E$6");
    set_print_area(session, " ").unwrap();
    page.settle();
    assert!(preview().print_area.is_empty());
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 3);
    assert!(cancel(session));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().print_area, "$E$6");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert!(preview().print_area.is_empty());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(preview().plan, saved.plan);
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("EditedArea.xlsx".into(), bytes);
    page.settle();
    let reopened = preview();
    assert_eq!(reopened.print_area, saved.print_area);
    assert_eq!(reopened.plan, saved.plan);
}

fn classic_with_us_formats() -> Page {
    Page::from_workbook(calc_host::HostSession::open(
        std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
        &calc_host::OpenPolicy::default(),
        calc_host::HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..Default::default() },
    ).unwrap())
}

/// Native-only: hold the Classic packet carrier until after Enter, the click and Ctrl+1.
#[test]
fn format_cells_follows_the_entry_and_reads_the_committed_revision() {
    for shortcut in [true, false] {
        let page = classic_with_us_formats();
        let session = page.session;
        let a1 = page.at(1, 1);
        session.begin_edit(a1, Some("=1234.5".into()));
        assert!(session.key(&key("Enter", false, false), Focus::Stage));
        assert!(session.defer_grid_click(move || session.select_cell(a1)));
        if shortcut {
            assert!(session.key(&key("1", false, true), Focus::Stage));
        } else {
            session.command(dna_kit::dialogs::format_cells::OPEN_NUMBER).unwrap();
        }
        assert_eq!(dialog::open(session), None);
        page.settle();
        dialog::poll(session);
        assert!(dialog::is_ready(session));
        assert_eq!(session.active(), Some(a1));
        assert_eq!(page.shown(a1), "1234.5");
        set(&page, "number.category", Value::Choice(Some("Custom".into())));
        set(&page, "number.code", Value::Text("$#,##0.00".into()));
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(format_of(&page, Area(a1, a1)).common.number_format.as_deref(), Some("$#,##0.00"));
        assert_eq!(page.shown(a1), "$1,234.50");
        assert_eq!(session.stamp().unwrap().model.0, 2);
    }
}

/// Native-only: hold the Classic carrier through Enter, Up and the next worksheet command.
#[test]
fn shortcuts_after_enter_and_up_use_the_reselected_cell() {
    for shortcut in ["1", "b", "Delete", "c", "d"] {
        let page = Page::open();
        let session = page.session;
        enter(&page, 4, 2, "42");
        let target = page.at(5, 2);
        let below = page.at(6, 2);
        session.select_cell(target);
        page.settle();
        session.begin_edit(target, Some("=1234".into()));
        let press = |name, ctrl| session.key_from_editor(&key(name, false, ctrl), None, (5, 5), |_| {});
        assert!(press("Enter", false));
        assert!(press("ArrowUp", false));
        assert!(press(shortcut, shortcut != "Delete"), "{shortcut}");
        if shortcut == "d" {
            // Fill commits too. It must leave the following shortcut in the queue.
            assert!(press("1", true));
        }
        assert_eq!(dialog::open(session), None);
        page.settle();
        assert_eq!(session.active(), Some(target), "{shortcut}");
        assert_eq!(page.shown(below), "");
        let format = |at| format_of(&page, Area(at, at)).common;
        match shortcut {
            "1" => {
                dialog::poll(session);
                assert!(dialog::is_ready(session));
                set(&page, "number.category", Value::Choice(Some("Custom".into())));
                set(&page, "number.code", Value::Text("0.00".into()));
                dialog::accept(session).unwrap();
                page.settle();
                assert_eq!(format(target).number_format.as_deref(), Some("0.00"));
                assert_ne!(format(below).number_format.as_deref(), Some("0.00"));
            }
            "b" => {
                assert_eq!(format(target).bold, Some(true));
                assert_eq!(format(below).bold, Some(false));
            }
            "Delete" => assert_eq!(page.shown(target), ""),
            "d" => {
                assert_eq!(page.shown(target), "42");
                dialog::poll(session);
                assert!(dialog::is_ready(session));
            }
            "c" => {
                session.select_cell(page.at(5, 3));
                page.settle();
                assert!(page.press("Ctrl+v", Focus::Stage));
                assert_eq!(session.entry(), "=1234");
            }
            _ => unreachable!(),
        }
    }
}

/// Native-only: deliver the selection frame ahead of the format reply, as the worker can.
#[test]
fn bold_accepts_the_selection_echo_but_rejects_a_different_target() {
    for move_again in [false, true] {
        let page = Page::open();
        let session = page.session;
        enter(&page, 5, 2, "=1234.5");
        let target = page.at(5, 2);
        let below = page.at(6, 2);
        session.select_cell(below);
        page.settle();
        assert!(session.key(&key("ArrowUp", false, false), Focus::Stage));
        assert_eq!(session.active(), Some(target));
        let before = session.selection().unwrap().seq;
        assert!(session.key(&key("b", false, true), Focus::Stage));

        // The usual settle loop answers every queued request before publishing frames.
        let select = page.sent.borrow_mut().pop_front().unwrap();
        session.deliver(page.port.handle(select));
        while page.host.advance() {}
        for packet in page.port.next_packets().unwrap() {
            session.deliver(packet);
        }
        assert_ne!(session.selection().unwrap().seq, before);
        assert_eq!(session.active(), Some(target));
        if move_again {
            session.select_cell(below);
        }
        page.settle();
        assert_eq!(format_of(&page, Area(target, target)).common.bold, Some(!move_again));
        assert_eq!(format_of(&page, Area(below, below)).common.bold, Some(false));
    }
}

/// Native-only: hold Enter, Up and the format key, then publish each worker frame before the next reply.
#[test]
fn quick_formats_after_enter_and_up_change_only_the_formula_and_undo_separately() {
    use calc_skin::UnderlineStyle;

    for (shortcut, number) in [
        ("i", None), ("u", None), ("5", None), ("b", None),
        ("!", Some("#,##0.00")), ("@", Some("h:mm AM/PM")), ("#", Some("d-mmm-yy")),
        ("$", Some("$#,##0.00_);($#,##0.00)")), ("%", Some("0%")), ("^", Some("0.00E+00")),
        ("~", Some("General")),
    ] {
        let page = Page::open();
        let session = page.session;
        let target = page.at(5, 2);
        let below = page.at(6, 2);
        session.select_cell(target);
        page.settle();
        if shortcut == "~" {
            assert!(page.press("Ctrl+Shift+%", Focus::Stage));
        }
        let format = |at| format_of(&page, Area(at, at)).common;
        let original = format(target);
        let blank = format(below);
        let mut expected = original.clone();
        match shortcut {
            "b" => expected.bold = Some(true),
            "i" => expected.italic = Some(true),
            "u" => expected.underline = Some(UnderlineStyle::Single),
            "5" => expected.strikethrough = Some(true),
            _ => expected.number_format = number.map(String::from),
        }
        assert_ne!(original, expected, "{shortcut}");
        session.begin_edit(target, Some("=1234.5".into()));
        let chord = KeyInput { shift: number.is_some(), ..key(shortcut, false, true) };
        for input in [key("Enter", false, false), key("ArrowUp", false, false), chord] {
            assert!(session.key_from_editor(&input, None, (7, 7), |_| {}), "{shortcut}");
        }
        // Like the worker, send the selection echo before answering the font query.
        loop {
            let Some(request) = page.sent.borrow_mut().pop_front() else { break };
            session.deliver(page.port.handle(request));
            while page.host.advance() {}
            for packet in page.port.next_packets().unwrap() {
                session.deliver(packet);
            }
        }
        assert_eq!(session.active(), Some(target), "{shortcut}");
        assert_eq!(format(target), expected, "{shortcut}");
        assert_eq!(format(below), blank, "{shortcut}");
        assert_eq!(page.shown(below), "", "{shortcut}");
        assert_eq!(session.entry(), "=1234.5", "{shortcut}");
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(format(target), original, "{shortcut}");
        assert_eq!(session.entry(), "=1234.5", "{shortcut}");
    }
}

/// Native-only: exercise the Windows round 4 shortcut settings over the Classic packet carrier.
#[test]
fn rapid_number_shortcuts_follow_the_workbook_region_and_widen_the_date() {
    for (shortcut, code, display) in [
        ("@", "hh:mm", "12:00"),
        ("$", "R#,##0.00;[Red]-R#,##0.00", "R1,234.50"),
        ("#", "dd-mmm-yy", "18-May-03"),
    ] {
        let page = classic_with_us_formats();
        page.host.set_number_shortcuts(calc_skin_host::NumberShortcuts {
            date: Some("dd-mmm-yy".into()),
            time: Some("hh:mm".into()),
            currency: Some("R#,##0.00;[Red]-R#,##0.00".into()),
        });
        let session = page.session;
        let at = page.at(5, 2);
        select(&page, (5, 2), (5, 2));
        let width = || calc_skin::worksheet_metrics(&geometry(&page)).width(2);
        let before = width();
        session.begin_edit(at, Some("=1234.5".into()));
        let chord = KeyInput { shift: true, ..key(shortcut, false, true) };
        for input in [key("Enter", false, false), key("ArrowUp", false, false), chord] {
            assert!(session.key_from_editor(&input, None, (7, 7), |_| {}));
        }
        page.settle();
        assert_eq!(session.active(), Some(at));
        assert_eq!(session.entry(), "=1234.5");
        assert_eq!(page.shown(page.at(6, 2)), "");
        if shortcut == "#" {
            assert_eq!(before, 64.);
            assert!(width() > before, "the date needs more than the standard {before} pixels");
        }
        assert_eq!(format_of(&page, Area(at, at)).common.number_format.as_deref(), Some(code));
        assert_eq!(page.shown(at), display);
        let fitted = width();
        let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = saved.clone();
        session.save_copy(move |result| *capture.borrow_mut() = Some(result.unwrap().1));
        page.settle();
        if shortcut == "$" {
            let xml = support::d1::part_text(saved.borrow().as_ref().unwrap(), "xl/styles.xml");
            assert!(xml.contains(&format!(r#"formatCode="{code}""#)), "{xml}");
            // Excel's rand format in calc-engine's dc_10y and l3 workbooks
            // uses the built-in red-negative two-decimal currency slot.
            assert!(xml.contains(r#"<numFmt numFmtId="8" "#), "{xml}");
            let sheet = support::d1::part_text(saved.borrow().as_ref().unwrap(), "xl/worksheets/sheet1.xml");
            let cell = sheet.split_once(r#"r="B5""#).unwrap().1.split_once('>').unwrap().0;
            let index: usize = cell.split_once(r#"s=""#).unwrap().1.split('"').next().unwrap().parse().unwrap();
            let xfs = xml.split_once("<cellXfs").unwrap().1.split_once("</cellXfs>").unwrap().0;
            let xf = xfs.split("<xf ").nth(index + 1).unwrap().split('>').next().unwrap();
            assert!(xf.contains(r#"numFmtId="8""#), "{xf}");
        }
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(width(), before);
        assert_eq!(session.entry(), "=1234.5");
        session.open("Formats.xlsx".into(), saved.take().unwrap());
        page.settle();
        let sheet = session.summary().unwrap().sheets[0].sheet;
        let at = calc_skin::grid::Key(sheet.0, sheet.1, 5, 2);
        assert_eq!(calc_skin::worksheet_metrics(&geometry_on(&page, sheet)).width(2), fitted);
        if shortcut == "#" {
            assert_eq!(fitted, 70., "Excel 16.0.20625 widened B to 52.5 points");
        }
        assert_eq!(format_of(&page, Area(at, at)).common.number_format.as_deref(), Some(code));
        assert_eq!(page.shown(at), display);
    }
}

fn start_rapid_formats(page: &Page, at: calc_skin::grid::Key) {
    let session = page.session;
    session.begin_edit(at, Some("=1234.5".into()));
    for input in [
        key("Enter", false, false), key("ArrowUp", false, false),
        key("b", false, true), key("i", false, true), key("u", false, true), key("5", false, true),
    ] {
        assert!(session.key_from_editor(&input, None, (7, 7), |_| {}));
    }
    // Click during the second font lookup, when the buttons can already be enabled.
    while session.stamp().unwrap().model.0 < 2 || !matches!(session.seam(), dna_kit::Seam::Idle) {
        let request = page.sent.borrow_mut().pop_front().expect("pending edit");
        session.deliver(page.port.handle(request));
        while page.host.advance() {}
        for packet in page.port.next_packets().unwrap() {
            session.deliver(packet);
        }
    }
    assert_eq!(session.stamp().unwrap().model.0, 2);
}

/// Native-only: hold back actual workbook packets as a frame close arrives during a font lookup.
#[test]
fn close_after_rapid_font_shortcuts_waits_and_a_view_switch_comes_after_both() {
    for switch in [false, true] {
        let page = classic_with_us_formats();
        let session = page.session;
        let area = select(&page, (5, 2), (5, 2));
        start_rapid_formats(&page, area.0);
        let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let close = replies.clone();
        session.after_input(move || close.borrow_mut().push(session.stamp().unwrap().model.0));
        assert!(replies.borrow().is_empty());
        if switch {
            session.show(calc_skin::ViewId(dna_view_notebook::ID.into()));
        }
        page.settle();
        // The switch was asked for last, so it drops none of what was typed before it (dc-z6mj9).
        assert_eq!(replies.take(), [5]);
        assert_eq!(format_of(&page, area).common.strikethrough, Some(true));
        assert_eq!(session.view().0, if switch { dna_view_notebook::ID } else { dna_view_classic::ID });
        // A fresh close on an idle page needs no further workbook traffic.
        let close = replies.clone();
        session.after_input(move || close.borrow_mut().push(session.stamp().unwrap().model.0));
        assert_eq!(replies.take(), [session.stamp().unwrap().model.0]);
    }
}

/// Native-only: inspect the actual print requests sent over Classic's packet carrier.
#[test]
fn print_after_rapid_font_shortcuts_uses_the_last_format_revision() {
    use calc_skin::{Message, WorkbookQuery, WorkbookRequest};
    for command in ["classic.print-preview", "classic.print-selection"] {
        let page = classic_with_us_formats();
        let session = page.session;
        let area = select(&page, (5, 2), (5, 2));
        start_rapid_formats(&page, area.0);
        session.command(command).unwrap();
        let mut printed = Vec::new();
        loop {
            let request = page.sent.borrow_mut().pop_front();
            let Some(request) = request else { break };
            if let Message::WorkbookRequest(WorkbookRequest::Ask { query, .. }) = &request.envelope.message {
                match query {
                    WorkbookQuery::PrintPreview { sheet } => {
                        assert_eq!(command, "classic.print-preview");
                        assert_eq!(*sheet, page.sheet);
                        printed.push(session.stamp().unwrap().model.0);
                    }
                    WorkbookQuery::PrintSelection { sheet, areas } => {
                        assert_eq!(command, "classic.print-selection");
                        assert_eq!(*sheet, page.sheet);
                        assert_eq!(areas, &[area]);
                        printed.push(session.stamp().unwrap().model.0);
                    }
                    _ => {}
                }
            }
            session.deliver(page.port.handle(request));
            while page.host.advance() {}
            for packet in page.port.next_packets().unwrap() {
                session.deliver(packet);
            }
        }
        page.settle();
        assert_eq!(session.stamp().unwrap().model.0, 5);
        assert_eq!(printed, [5], "{command}");
    }
}

/// Native-only: capture the workbook at the point where Classic asks its file carrier to save.
#[test]
fn save_after_rapid_font_shortcuts_includes_all_four_effects_and_precedes_undo() {
    for command in ["file.save", "file.save-as", "file.download-copy"] {
        let page = classic_with_us_formats();
        let session = page.session;
        let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = saved.clone();
        // The program reads the workbook when it is asked; a page downloads it.
        let taken = capture.clone();
        dna_kit::files::serve(session, dna_kit::files::Carrier {
            program: (command != "file.download-copy").then(|| std::rc::Rc::new(move |asked: &str| {
                assert_eq!(asked, command);
                let taken = taken.clone();
                session.save_copy(move |result| {
                    assert!(taken.replace(Some(result.unwrap().1)).is_none());
                });
                Ok(())
            }) as std::rc::Rc<dyn Fn(&str) -> Result<(), String>>),
            read: std::rc::Rc::new(|_, done| done(Ok(Vec::new()))),
        choose: std::rc::Rc::new(|| unreachable!("nothing is opened")),
            download: std::rc::Rc::new(move |_, bytes| {
                assert!(capture.replace(Some(bytes.to_vec())).is_none());
                Ok(())
            }),
        });
        let at = page.at(5, 2);
        select(&page, (5, 2), (5, 2));
        let mut expected = format_of(&page, Area(at, at)).common;
        expected.bold = Some(true);
        expected.italic = Some(true);
        expected.underline = Some(calc_skin::UnderlineStyle::Single);
        expected.strikethrough = Some(true);
        start_rapid_formats(&page, at);
        session.command(command).unwrap();
        assert!(session.key(&key("z", false, true), Focus::Stage));
        page.settle();
        let mut undone = expected.clone();
        undone.strikethrough = Some(false);
        assert_eq!(format_of(&page, Area(at, at)).common, undone);
        session.open("Saved.xlsx".into(), saved.take().expect("one completed save"));
        page.settle();
        let sheet = session.summary().unwrap().sheets[0].sheet;
        let at = calc_skin::grid::Key(sheet.0, sheet.1, 5, 2);
        assert_eq!(format_of(&page, Area(at, at)).common, expected, "{command}");
        session.select_cell(at);
        page.settle();
        assert_eq!(session.entry(), "=1234.5");
        assert_eq!(page.shown(calc_skin::grid::Key(sheet.0, sheet.1, 6, 2)), "");
    }
}

/// Native-only: hold all replies until several shortcuts are waiting on the same entry.
#[test]
fn rapid_font_and_number_shortcuts_wait_for_each_previous_change() {
    let page = classic_with_us_formats();
    let session = page.session;
    let target = page.at(5, 2);
    let below = page.at(6, 2);
    session.select_cell(target);
    page.settle();
    let format = |at| format_of(&page, Area(at, at)).common;
    let blank = format(below);
    session.begin_edit(target, Some("=1234.5".into()));
    for input in [
        key("Enter", false, false), key("ArrowUp", false, false),
        key("b", false, true), key("i", false, true),
        KeyInput { shift: true, ..key("%", false, true) },
        key("u", false, true), key("5", false, true), key("b", false, true),
        key("ArrowDown", false, false),
    ] {
        assert!(session.key_from_editor(&input, None, (7, 7), |_| {}), "{input:?}");
    }
    page.settle();
    let mut expected = blank.clone();
    expected.italic = Some(true);
    expected.number_format = Some("0%".into());
    expected.underline = Some(calc_skin::UnderlineStyle::Single);
    expected.strikethrough = Some(true);
    assert_eq!(format(target), expected);
    assert_eq!(format(below), blank);
    assert_eq!(session.active(), Some(below));
    assert_eq!(page.shown(target), "123450%");
    assert_eq!(page.shown(below), "");
    assert_eq!(session.stamp().unwrap().model.0, 7);
    assert!(page.press("Ctrl+z", Focus::Stage));
    expected.bold = Some(true);
    assert_eq!(format(target), expected);
}

/// Native-only: runs the Classic shortcuts and Format Cells over the workbook carrier.
#[test]
fn classic_grouped_formats_keep_each_sheets_styles_edges_and_widths() {
    use calc_skin::grid::{Key, Sheet};

    let page = classic_with_us_formats();
    let session = page.session;
    let original = page.sheet;
    let at = |sheet: Sheet| Key(sheet.0, sheet.1, 2, 2);
    let common = |sheet| format_of(&page, Area(at(sheet), at(sheet))).common;
    enter(&page, 2, 2, "=1234.5");
    session.select_cell(at(original));
    page.settle();
    assert!(page.press("Ctrl+i", Focus::Stage));
    assert!(page.press("Shift+F11", Focus::Stage));
    let new = session.summary().unwrap().sheets[0].sheet;
    session.select_cell(at(new));
    page.settle();
    session.begin_edit(at(new), Some("abc".into()));
    session.commit_edit();
    page.settle();
    session.select_cell(at(new));
    session.group_worksheets(vec![new, original]);
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, [new, original]);

    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+b", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    for sheet in [new, original] {
        assert_eq!(common(sheet).bold, Some(true));
        assert_eq!(common(sheet).italic, Some(sheet == original));
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    for sheet in [new, original] {
        assert_eq!(common(sheet).bold, Some(false));
        assert_eq!(common(sheet).italic, Some(sheet == original));
    }

    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    assert!(dialog::is_ready(session));
    dialog::show(session, "border");
    assert_eq!(dialog::key(session, &key("o", true, false), DialogFocus::Frame), KeyAction::Press("border.preset-outline"));
    dialog::show(session, "fill");
    set(&page, "fill.color", Value::Choice(Some("FFFF00".into())));
    assert_eq!(dialog::key(session, &key("Enter", false, false), DialogFocus::Frame), KeyAction::Accept);
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    let left = |sheet: Sheet| {
        let a2 = Key(sheet.0, sheet.1, 2, 1);
        format_of(&page, Area(a2, a2)).common.borders.right
    };
    let thin = EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic };
    for sheet in [new, original] {
        assert_eq!(common(sheet).fill_color, Some(FormatColor::Rgb([255, 255, 0])));
        assert_eq!(common(sheet).borders.left, Some(thin));
        assert_eq!(left(sheet), Some(thin));
        assert_eq!(common(sheet).italic, Some(sheet == original));
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    for sheet in [new, original] {
        assert_eq!(common(sheet).pattern, Some(FillPattern::None));
        assert_eq!(common(sheet).borders.left, Some(EdgeStroke::NONE));
        assert_eq!(left(sheet), Some(EdgeStroke::NONE));
    }

    let width = |sheet| calc_skin::worksheet_metrics(&geometry_on(&page, sheet)).width(2);
    let widths = [new, original].map(width);
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+Shift+#", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(width(new), widths[0]);
    assert!(width(original) > widths[1]);
    assert_eq!(common(new).number_format, common(original).number_format);
    assert_eq!(page.shown(at(new)), "abc");
    assert_eq!(page.shown(at(original)), "18-May-03");
    let fitted = [new, original].map(width);
    let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = saved.clone();
    session.save_copy(move |result| *capture.borrow_mut() = Some(result.unwrap().1));
    page.settle();
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!([new, original].map(width), widths);
    for sheet in [new, original] {
        assert_eq!(common(sheet).number_format.as_deref(), Some("General"));
    }

    session.open("Grouped formats.xlsx".into(), saved.take().unwrap());
    page.settle();
    let tabs = session.summary().unwrap().sheets;
    assert_eq!(tabs.len(), 2);
    let reopened = [tabs[0].sheet, tabs[1].sheet];
    assert_eq!(reopened.map(width), fitted);
    assert_eq!(page.shown(at(reopened[0])), "abc");
    assert_eq!(page.shown(at(reopened[1])), "18-May-03");
    for (index, sheet) in reopened.into_iter().enumerate() {
        assert_eq!(common(sheet).italic, Some(index == 1));
        assert_eq!(common(sheet).number_format.as_deref(), Some("d-mmm-yy"));
    }
}

/// Native-only: runs Home and Format Cells through the Classic shell and workbook carrier.
#[test]
fn classic_grouped_home_borders_share_edges_and_restore_each_sheets_diagonals() {
    use calc_skin::grid::{Key, Sheet};

    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(1, 1));
    page.settle();
    assert!(page.press("Shift+F11", Focus::Stage));
    let second = session.summary().unwrap().sheets[0].sheet;
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let select_block = |sheet| {
        session.select_cell(at(sheet, 2, 2));
        page.settle();
        assert!(page.press("Shift+ArrowRight", Focus::Stage));
        assert!(page.press("Shift+ArrowDown", Focus::Stage));
    };
    select_block(second);
    assert!(page.press("Ctrl+1", Focus::Stage));
    dialog::poll(session);
    dialog::show(session, "border");
    set(&page, "border.style", Value::Choice(Some("thin".into())));
    dialog::press(session, "border.diagonal-up");
    dialog::press(session, "border.diagonal-down");
    dialog::accept(session).unwrap();
    page.settle();

    assert!(page.press("Shift+F11", Focus::Stage));
    let first = session.summary().unwrap().sheets[0].sheet;
    select_block(first);
    session.group_worksheets(vec![first, second]);
    page.settle();
    let selection = session.selection().unwrap();
    assert_eq!(selection.grouped, [first, second]);
    assert_eq!(selection.target, SourceRef::Cells {
        sheet: first, areas: vec![Area(at(first, 2, 2), at(first, 3, 3))],
    });
    let edges = |sheet| format_of(&page, Area(at(sheet, 2, 2), at(sheet, 3, 3))).common.borders;
    let facing = |sheet| {
        let below = at(sheet, 4, 2);
        format_of(&page, Area(below, below)).common.borders.top
    };
    let none = Some(EdgeStroke::NONE);
    let stroke = |line| Some(EdgeStroke { line, color: FormatColor::Automatic });
    let thin = stroke(BorderLine::Thin);
    let blank = edges(page.sheet);
    assert_eq!(edges(first), blank);
    assert_eq!(edges(second).diagonal_up, thin);
    assert_eq!(edges(second).diagonal_down, thin);
    let mut before = session.stamp().unwrap().model;
    let mut check = |outside, inside, bottom, clear: bool| {
        assert_eq!(session.stamp().unwrap().model.0, before.0 + 1, "{:?}", session.last_refusal());
        before = session.stamp().unwrap().model;
        for sheet in [first, second] {
            let b = edges(sheet);
            assert_eq!([b.top, b.left, b.right], [outside; 3], "{before:?} {sheet:?}");
            assert_eq!([b.inside_horizontal, b.inside_vertical], [inside; 2]);
            assert_eq!([b.bottom, facing(sheet)], [bottom; 2]);
            let diagonal = if sheet == second && !clear { thin } else { none };
            assert_eq!([b.diagonal_up, b.diagonal_down], [diagonal; 2]);
        }
        assert_eq!(edges(page.sheet), blank);
        assert_eq!(facing(page.sheet), none);
    };
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    check(thin, none, thin, false);
    key_tip(&page, &["h", "b", "a"]);
    check(thin, thin, thin, false);
    key_tip(&page, &["h", "b", "t"]);
    let thick = stroke(BorderLine::Thick);
    check(thick, thin, thick, false);
    key_tip(&page, &["h", "b", "b"]);
    let double = stroke(BorderLine::Double);
    check(thick, thin, double, false);
    key_tip(&page, &["h", "b", "o"]);
    check(thick, thin, thin, false);
    key_tip(&page, &["h", "b", "n"]);
    check(none, none, none, true);
    assert!(page.press("Ctrl+z", Focus::Stage));
    check(thick, thin, thin, false);
}

/// Native-only: drives Classic with a merge on the second grouped worksheet.
#[test]
fn classic_grouped_home_borders_refuse_inside_lines_through_a_merge_on_another_sheet() {
    use calc_skin::grid::Key;

    let page = Page::open();
    let session = page.session;
    let original = select(&page, (2, 2), (3, 3));
    key_tip(&page, &["h", "m", "m"]);
    assert_eq!(geometry(&page).merges, [original]);
    assert!(page.press("Shift+F11", Focus::Stage));
    let new = session.summary().unwrap().sheets[0].sheet;
    let block = Area(Key(new.0, new.1, 2, 2), Key(new.0, new.1, 3, 3));
    session.select_cell(block.0);
    session.group_worksheets(vec![new, page.sheet]);
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert_eq!(session.selection().unwrap().grouped, [new, page.sheet]);
    let before = session.stamp().unwrap().model;
    key_tip(&page, &["h", "b", "a"]);
    assert!(matches!(session.last_refusal(),
        Some(calc_skin::Refusal::NotModelled { what, .. }) if what.contains("merged cells")));
    assert_eq!(session.stamp().unwrap().model, before);
    for area in [block, original] {
        let edges = format_of(&page, area).common.borders;
        assert_eq!([edges.top, edges.inside_horizontal, edges.inside_vertical], [Some(EdgeStroke::NONE); 3]);
    }
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    for area in [block, original] {
        let edges = format_of(&page, area).common.borders;
        assert_eq!(edges.top.unwrap().line, BorderLine::Thin);
        assert_eq!([edges.inside_horizontal, edges.inside_vertical], [Some(EdgeStroke::NONE); 2]);
    }
}

/// Native-only: drives the sheet commands and the Unhide dialog through the shell and a real workbook session.
#[test]
fn dc_qwlhk__sheet_commands_follow_the_host_and_unhide_never_lists_a_very_hidden_sheet() {
    use calc_host::{SheetChange, SkinIntent, WorkbookCommand};
    use calc_skin::grid::Sheet;
    use dna_kit::dialogs::sheet_tabs;

    let mut book = calc_host::HostSession::open(
        std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
        &calc_host::OpenPolicy::default(),
        calc_host::HostOptions::default(),
    ).unwrap();
    let mut run = |sheet, change| {
        assert!(book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet { sheet, change })).accepted());
        book.host().sheets().last().unwrap().id()
    };
    let chart = run(None, SheetChange::AddChart { name: "Chart1".into() });
    let away = run(None, SheetChange::Add { name: "Away".into() });
    let secret = run(None, SheetChange::Add { name: "Secret".into() });
    run(Some(away), SheetChange::Hide);
    run(Some(secret), SheetChange::SetVisibility(calc_host::SheetVisibility::VeryHidden));

    let page = Page::from_workbook(book);
    let session = page.session;
    let tabs = || session.summary().unwrap().sheets.iter()
        .map(|entry| format!("{}{}", entry.name, if entry.visible { "" } else { "~" }))
        .collect::<Vec<_>>().join("|");
    let active = || {
        let sheet = session.active_sheet().unwrap();
        session.summary().unwrap().sheets.into_iter().find(|entry| entry.sheet == sheet).unwrap().name
    };
    // Go To stays where it is when the cells are on a hidden sheet, as the Name Box does.
    let here = active();
    assert!(page.press("F5", Focus::Stage));
    dialog::poll(session);
    set(&page, "go-to.reference", Value::Text("Away!B2".into()));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(active(), here);
    assert!(session.notice().contains("hidden sheet Away"), "{}", session.notice());
    // The host picks the sheet. The page asks for no selection of its own.
    let command = |name: &'static str| {
        session.command(name).unwrap();
        assert_eq!(page.carry(), 0, "{name} selected a second time");
    };
    session.select_cell(page.at(3, 2));
    page.settle();
    command("grid.new-worksheet");
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet5|Chart1|Away~|Secret~", "Sheet5"));
    command("grid.insert-worksheet");
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet6|Sheet5|Chart1|Away~|Secret~", "Sheet6"));
    command(sheet_tabs::DELETE);
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet5|Chart1|Away~|Secret~", "Sheet5"));

    // A chart sheet takes the same commands, and is hidden to its neighbour.
    let mut on_chart = session.selection().unwrap();
    on_chart.target = SourceRef::Sheet(Sheet::of(chart));
    on_chart.active = None;
    session.select(on_chart);
    page.settle();
    assert_eq!(active(), "Chart1");
    command("grid.insert-worksheet");
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet5|Sheet6|Chart1|Away~|Secret~", "Sheet6"));
    session.operate(calc_skin::Operation::Undo, None);
    page.settle();
    assert_eq!(active(), "Chart1");
    command(sheet_tabs::HIDE);
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet5|Chart1~|Away~|Secret~", "Sheet5"));

    // Unhide lists what is hidden, not what is very hidden, and goes to the sheet it shows.
    command(sheet_tabs::UNHIDE);
    dialog::poll(session);
    let listed = dialog::read(session, |state| {
        state.list_choices("unhide.sheet").iter().map(|choice| choice.label.clone()).collect::<Vec<_>>()
    }).unwrap();
    assert_eq!(listed, ["Chart1", "Away"]);
    set(&page, "unhide.sheet", Value::Choice(Some(format!("{}:{}", Sheet::of(away).0, Sheet::of(away).1))));
    dialog::accept(session).unwrap();
    assert_eq!(page.carry(), 0);
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet1|Sheet5|Chart1~|Away|Secret~", "Away"));

    // Deleting a sheet that holds something waits for the person, and their yes reaches the host.
    enter(&page, 1, 1, "7");
    session.command(sheet_tabs::DELETE).unwrap();
    page.settle();
    let question = Some((session.active_sheet().unwrap(),
        "This sheet will be permanently deleted. Do you want to continue?".to_owned()));
    assert_eq!(session.reviewed_deletion(), question);
    assert_eq!(tabs(), "Sheet1|Sheet5|Chart1~|Away|Secret~");
    session.cancel();
    page.settle();
    assert_eq!((session.reviewed_deletion(), tabs().as_str()), (None, "Sheet1|Sheet5|Chart1~|Away|Secret~"));
    session.command(sheet_tabs::DELETE).unwrap();
    page.settle();
    assert_eq!(session.reviewed_deletion(), question);
    session.apply_review();
    page.settle();
    assert_eq!((tabs().as_str(), active().as_str()), ("Sheet5|Chart1~|Away|Secret~", "Sheet5"));
}

/// Native-only: links the workbook service to drive Move or Copy over the shell's packet carrier.
#[test]
fn move_or_copy_makes_a_copy_before_the_chosen_sheet_or_at_the_end() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "7");
    enter(&page, 1, 2, "=A1*3");
    let tabs = || {
        let sheets = session.summary().unwrap().sheets;
        sheets.iter().map(|entry| entry.name.clone()).collect::<Vec<_>>().join("|")
    };
    let first = tabs();
    let shown = |name: &str| {
        let sheets = session.summary().unwrap().sheets;
        let sheet = sheets.iter().find(|entry| entry.name == name).unwrap().sheet;
        assert_eq!(session.active().map(|at| calc_skin::grid::Sheet(at.0, at.1)), Some(sheet), "the copy is shown");
        page.shown(calc_skin::grid::Key(sheet.0, sheet.1, 1, 2))
    };
    let copy = |end: bool| {
        let state = open(&page, dna_kit::dialogs::sheet_tabs::MOVE_COPY);
        assert_eq!(state.flag("move-copy.copy"), Some(false));
        let choices = state.list_choices("move-copy.before");
        let choice = if end { choices.last() } else { choices.first() }.unwrap().value.clone();
        set(&page, "move-copy.before", Value::Choice(Some(choice)));
        set(&page, "move-copy.copy", Value::Flag(Some(true)));
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(dialog::open(session), None);
    };
    copy(false);
    assert_eq!(tabs(), format!("{first} (2)|{first}"));
    assert_eq!(shown(&format!("{first} (2)")), "21");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(tabs(), first);
    copy(true);
    assert_eq!(tabs(), format!("{first}|{first} (2)"));
    assert_eq!(shown(&format!("{first} (2)")), "21");
}

/// Native-only: links the workbook service to drive Tab Color over the shell's packet carrier (U0.10, dc-e0v7r.2).
#[test]
fn dc_e0v7r_2__tab_color_offers_the_theme_and_colors_every_sheet_of_the_group() {
    use dna_kit::dialogs::sheet_tabs::TAB_COLOR;
    let page = Page::open();
    let session = page.session;
    let colors = || session.summary().unwrap().sheets.iter()
        .map(|entry| entry.tab_color.as_ref().map(|tab| (tab.color.clone(), tab.rgb.clone()))).collect::<Vec<_>>();
    let choose = |value: &str| {
        set(&page, "tab-color.color", Value::Choice(Some(value.into())));
        dialog::accept(session).unwrap();
        page.settle();
        assert_eq!(dialog::open(session), None, "{value}: {:?}", session.last_refusal());
    };
    session.command("grid.new-worksheet").unwrap();
    page.settle();
    assert_eq!(colors(), [None, None]);

    let state = open(&page, TAB_COLOR);
    assert_eq!(state.choice("tab-color.color"), Some("none"));
    let theme = state.list_choices("tab-color.color");
    assert_eq!(theme.len(), 60);
    let light = theme.iter().find(|choice| choice.label == "Accent 2, Lighter 60%").unwrap().value.clone();
    choose(&light);
    let tint = calc_skin::PaletteColor::Theme { index: 5, tint: 19660 };
    assert_eq!(colors()[1].as_ref().map(|(color, _)| color), Some(&tint));
    // The dialog opens on the color the tab has.
    assert_eq!(open(&page, TAB_COLOR).choice("tab-color.color"), Some(light.as_str()));
    dialog::close(session);

    // A group of sheets with different colors shows none chosen and takes one color, undone in one step.
    let before = colors();
    session.command("classic.select-all-sheets").unwrap();
    page.settle();
    assert_eq!(open(&page, TAB_COLOR).choice("tab-color.color"), None);
    choose("FFC000");
    let orange = Some((calc_skin::PaletteColor::Rgb("FFC000".into()), "FFC000".to_owned()));
    assert_eq!(colors(), [orange.clone(), orange]);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(colors(), before);
    session.command("edit.redo").unwrap();
    page.settle();
    session.command("classic.select-all-sheets").unwrap();
    page.settle();
    open(&page, TAB_COLOR);
    choose("none");
    assert_eq!(colors(), [None, None]);
}

/// Native-only: links the workbook service to drive the protection dialogs over the shell's packet carrier (U0.11,
/// dc-7z17s). The texts and what follows what are Excel's (docs/research/protection-2026-12-22).
#[test]
fn dc_7z17s__protect_sheet_asks_twice_for_a_password_and_unprotect_takes_only_that_one() {
    use dna_kit::dialogs::protection::{self, SHEET};
    let page = Page::open();
    let session = page.session;
    let protection = || session.summary().unwrap().sheets[0].protection;
    let ok = || {
        dialog::accept(session).unwrap();
        page.settle();
        dialog::poll(session);
    };
    let text = |id, text: &str| set(&page, id, Value::Text(text.into()));

    let state = open(&page, SHEET);
    assert_eq!(dialog::open(session), Some("protect-sheet"));
    let on = ["protection.contents", "allow.select-locked", "allow.select-unlocked", "allow.format-cells", "allow.scenarios"]
        .map(|id| state.flag(id).unwrap());
    assert_eq!(on, [true, true, true, false, false]);
    // OK is grey with nothing to protect, for the keyboard too.
    set(&page, "protection.contents", Value::Flag(Some(false)));
    assert!(!dialog::state(session).unwrap().accepts);
    assert!(dialog::accept(session).is_err());
    set(&page, "protection.contents", Value::Flag(Some(true)));

    text("protection.password", "Sesame");
    set(&page, "allow.format-cells", Value::Flag(Some(true)));
    let told = dna_shell::workbook::probe(session)["dialog"].to_string();
    assert!(!told.contains("Sesame"), "{told}");
    ok();
    assert_eq!(dialog::open(session), Some("confirm-sheet-password"));
    text("protection.again", "sesame");
    ok();
    // A different password brings the first dialog back, filled in, and nothing is protected.
    assert_eq!((dialog::open(session), protection()), (Some("protect-sheet"), None));
    let back = dialog::state(session).unwrap();
    assert_eq!(back.message.as_deref(), Some("Confirmation password is not identical."));
    assert_eq!((back.text("protection.password"), back.flag("allow.format-cells")), ("Sesame", Some(true)));
    ok();
    // Cancel forgets the password.
    dialog::key(session, &key("Escape", false, false), DialogFocus::Frame);
    page.settle();
    assert_eq!((dialog::open(session), protection()), (None, None));
    assert_eq!(open(&page, SHEET).text("protection.password"), "");
    text("protection.password", "Sesame");
    set(&page, "allow.sort", Value::Flag(Some(true)));
    ok();
    text("protection.again", "Sesame");
    ok();
    assert_eq!(dialog::open(session), None);
    let held = protection().unwrap();
    assert!(held.password && held.allowed.sort && !held.allowed.format_cells);
    assert_eq!(protection::sheet_caption(session), "Unprotect Sheet...");
    let state = state_of(&page, SHEET);
    assert_eq!((state.enabled, state.checked, state.caption), (true, Reading::Known(true), Some("Unprotect Sheet...")));

    // A wrong password closes the dialog, says so and leaves the protection.
    open(&page, SHEET);
    assert_eq!(dialog::open(session), Some("unprotect-sheet"));
    text("protection.password", "sesame");
    ok();
    assert_eq!((dialog::open(session), protection()), (None, Some(held)));
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::WrongPassword));
    open(&page, SHEET);
    text("protection.password", "Sesame");
    ok();
    assert_eq!(protection(), None);

    // The sheet keeps its own last choice, without the password; another sheet starts from Excel's. Without a password
    // Unprotect asks nothing.
    let state = open(&page, SHEET);
    assert_eq!((state.flag("allow.sort"), state.text("protection.password")), (Some(true), ""));
    ok();
    assert_eq!(dialog::open(session), None);
    session.command(SHEET).unwrap();
    page.settle();
    assert_eq!((dialog::open(session), protection()), (None, None));
    session.command("grid.new-worksheet").unwrap();
    page.settle();
    assert_eq!(open(&page, SHEET).flag("allow.sort"), Some(false));
    dialog::close(session);
    // Not for a group of sheets.
    session.command("classic.select-all-sheets").unwrap();
    page.settle();
    let state = state_of(&page, SHEET);
    assert_eq!((state.enabled, state.reason.as_deref()), (false, Some("Ungroup the sheets first.")));
}

/// Native-only: links the workbook service to drive Protect Workbook over the shell's packet carrier (U0.11, dc-7z17s).
#[test]
fn dc_7z17s__protect_workbook_greys_what_changes_the_sheets() {
    use dna_kit::dialogs::{protection::WORKBOOK, sheet_tabs};
    let page = Page::open();
    let session = page.session;
    enter(&page, 1, 1, "5");
    session.command("grid.new-worksheet").unwrap();
    page.settle();
    let structure = [sheet_tabs::DELETE, sheet_tabs::HIDE, sheet_tabs::MOVE_COPY, sheet_tabs::TAB_COLOR, sheet_tabs::UNHIDE,
        "sheet.rename", "grid.insert-worksheet", "grid.new-worksheet"];
    let state = open(&page, WORKBOOK);
    assert_eq!(state.spec.title, "Protect Structure and Windows");
    assert_eq!((state.flag("protection.structure"), state.flag("protection.windows")), (Some(true), Some(false)));
    set(&page, "protection.structure", Value::Flag(Some(false)));
    assert!(dialog::accept(session).is_err());
    set(&page, "protection.structure", Value::Flag(Some(true)));
    dialog::accept(session).unwrap();
    page.settle();
    assert_eq!(state_of(&page, WORKBOOK).checked, Reading::Known(true));
    for command in structure {
        let state = state_of(&page, command);
        assert_eq!((state.enabled, state.reason.as_deref()), (false, Some("Workbook is protected and cannot be changed.")), "{command}");
        assert!(session.command(command).is_err(), "{command}");
    }
    assert!(state_of(&page, "edit.undo").enabled, "protecting the workbook keeps the history");
    // Its cells can still be changed, and without a password it opens at once.
    enter(&page, 1, 1, "6");
    session.command(WORKBOOK).unwrap();
    page.settle();
    assert_eq!(dialog::open(session), None);
    for command in structure {
        assert_eq!(state_of(&page, command).reason, None, "{command}");
    }
}

/// Native-only: links the workbook service to open a file over the shell's packet carrier (U0.11).
#[test]
fn a_file_saved_with_a_password_asks_for_it_and_opens_with_the_answer() {
    let file = include_bytes!("../../../crates/calc-doc/tests/fixtures/encrypted/agile.xlsx").to_vec();
    let page = Page::open();
    let session = page.session;
    let name = || session.summary().unwrap().name;
    let before = name();
    let answer = |password: &str| {
        session.open("Locked.xlsx".into(), file.clone());
        page.settle();
        assert_eq!(dialog::open(session), Some("open-password"));
        assert_eq!(dialog::state(session).unwrap().text("protection.password"), "", "nothing is kept from before");
        assert_eq!(name(), before, "the open workbook stays until the file opens");
        set(&page, "protection.password", Value::Text(password.into()));
        let told = dna_shell::workbook::probe(session)["dialog"].to_string();
        assert!(password.is_empty() || !told.contains(password), "{told}");
        dialog::accept(session).unwrap();
        page.settle();
        dialog::poll(session);
        assert_eq!(dialog::open(session), None);
    };
    answer("wrong");
    assert_eq!((name(), session.last_refusal()), (before.clone(), Some(calc_skin::Refusal::WrongPassword)));
    answer("p\u{e4}ssw\u{f6}rd");
    assert_eq!(name(), "Locked.xlsx");
    assert_eq!(page.shown(page.at(1, 1)), "42.5");
}

fn state_of(page: &Page, command: &str) -> dna_kit::commands::CommandState {
    page.session.command_state(&dna_kit::commands::CommandId::from(command)).unwrap()
}

/// Native-only: uses the native workbook service. The window follows the program's list while it is open, and says
/// what the program refuses.
#[test]
fn add_ins_shows_the_programs_list_while_it_is_open() {
    let page = Page::open();
    let desk = calc_skin_host::AddinDesk::new(calc_skin_host::page_addin_routes());
    page.host.offer_addins(desk.clone());
    let session = page.session;
    let watches = session.open_watches();
    session.command("classic.add-ins").unwrap();
    page.settle();
    dialog::poll(session);
    assert_eq!(dialog::open(session), Some("add-ins"));
    assert_eq!(session.open_watches(), watches + 1);

    let ask = |command| {
        let said = std::rc::Rc::new(std::cell::RefCell::new(None));
        let heard = said.clone();
        session.operate_then(calc_skin::Operation::Addin(command), None, move |done| {
            *heard.borrow_mut() = Some(done.map(drop).map_err(dna_kit::refusal_text));
        });
        page.settle();
        said.take().expect("an answer")
    };
    assert!(ask(calc_skin::AddinCommand::Browse).unwrap_err().contains("no file dialog"));
    assert!(ask(calc_skin::AddinCommand::Unload { id: "none".into() }).is_err());

    // Windows compatibility belongs to one add-in, where the program has that choice for it.
    let listed = |id: &str, windows_compatibility| calc_skin::AddinSummary {
        id: id.into(),
        kind: calc_skin::AddinKind::Xll,
        label: id.into(),
        state: calc_skin::AddinState::Failed,
        origin: calc_skin::AddinOrigin::File,
        place: id.into(),
        features: calc_skin::AddinFeatures::default(),
        approval: None,
        error: Some("It is built for Windows.".into()),
        notes: Vec::new(),
        windows_compatibility,
        security: windows_compatibility.map(|_| calc_skin::AddinSecurity {
            own: None,
            levels: vec![calc_skin::MacroSecurity::Off, calc_skin::MacroSecurity::Unguarded],
            default: None,
        }),
    };
    desk.set(listed("windows.xll", Some(false)));
    desk.set(listed("anywhere.xll", None));
    let on = |id: &str| calc_skin::AddinCommand::WindowsCompatibility { id: id.into(), on: true };
    ask(on("windows.xll")).unwrap();
    assert!(ask(on("anywhere.xll")).unwrap_err().contains("runs the same"));
    let list = desk.list().addins;
    assert_eq!((list[0].windows_compatibility, list[0].state, &list[0].error), (Some(true), calc_skin::AddinState::NotLoaded, &None));

    // So does its macro security (dc-15dk): the levels the program names, or the default again.
    let level = |id: &str, level| calc_skin::AddinCommand::MacroSecurity { id: id.into(), level };
    let own = || desk.list().addins[0].security.clone().unwrap().own;
    ask(level("windows.xll", Some(calc_skin::MacroSecurity::Unguarded))).unwrap();
    assert_eq!(own(), Some(calc_skin::MacroSecurity::Unguarded));
    assert!(ask(level("windows.xll", Some(calc_skin::MacroSecurity::Guarded))).unwrap_err().contains("cannot run at Guarded"));
    assert!(ask(level("anywhere.xll", None)).unwrap_err().contains("keeps no macro security"));
    ask(level("windows.xll", None)).unwrap();
    assert_eq!(own(), None);

    session.command(dialog::CANCEL).unwrap();
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.open_watches(), watches);

    // The window says what holds for an add-in without a choice of its own, so the answer names the default.
    let told = session.watch(query::AddinsOf {});
    page.settle();
    let dna_kit::Live::Ready(answer) = session.read(told) else { panic!("the list arrived") };
    let defaults: Vec<_> = answer.body.addins.iter().map(|addin| addin.security.as_ref().map(|security| security.default)).collect();
    assert_eq!(defaults, [Some(Some(calc_skin::MacroSecurity::Off)), None]);
}

/// Native-only: mounts the shell on the real workbook service. "Run a macro" runs a loaded add-in's command by its name,
/// in any case and with or without a dot, as Excel's Macros window does (dc-d7fnu). An unknown name is still refused.
#[test]
fn dc_d7fnu_run_a_macro_runs_the_command_of_an_addin() {
    #[derive(Default)]
    struct Ran(Vec<String>);
    impl calc_skin_host::AddinProvider for Ran {
        fn browse(&mut self) -> Result<Option<calc_skin::AddinSummary>, String> {
            Ok(None)
        }
        fn load(&mut self, _: calc_skin_host::AddinLoad<'_>) -> calc_skin_host::AddinLoaded {
            unreachable!()
        }
        fn unload(&mut self, _: &calc_skin::AddinSummary) -> calc_skin_host::AddinUnloaded {
            unreachable!()
        }
        fn run(&mut self, addin: &calc_skin::AddinSummary, command: &str, _: calc_skin::WorkbookId) -> Result<(), String> {
            self.0.push(format!("{}: {command}", addin.id));
            Ok(())
        }
    }
    let page = Page::open();
    let desk = calc_skin_host::AddinDesk::new(calc_skin_host::page_addin_routes());
    page.host.offer_addins(desk.clone());
    desk.set(calc_skin::AddinSummary {
        id: "web.xll".into(),
        kind: calc_skin::AddinKind::Xll,
        label: "Web".into(),
        state: calc_skin::AddinState::Loaded,
        origin: calc_skin::AddinOrigin::File,
        place: "web.xll".into(),
        features: calc_skin::AddinFeatures::default().with_commands(vec!["WEBVIEW.PANE".into(), "Refresh".into()]),
        approval: None,
        error: None,
        notes: Vec::new(),
        windows_compatibility: None,
        security: None,
    });
    let mut ran = Ran::default();
    for name in ["webview.pane", "REFRESH", "Nobody.Knows"] {
        let run = dna_kit::Invocation { command: dna_kit::page::REVIEW_MACRO.into(), args: name.into() };
        page.session.run(&run).unwrap();
        page.settle();
        while desk.serve(&mut ran) {}
        page.settle();
    }
    assert_eq!(ran.0, ["web.xll: WEBVIEW.PANE", "web.xll: Refresh"]);
}
