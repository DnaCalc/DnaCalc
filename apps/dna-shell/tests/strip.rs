//! U0.15d (dc-ukty1): the status strip as ordered items, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key};
use calc_skin::{
    Batch, Change, ModelChange, Operation, Refusal, SourceRef, ValidationAllow, ValidationOperator, ValidationRule,
    ViewId,
};
use dna_kit::commands::{CommandError, CommandId};
use dna_kit::{Focus, Invocation, Live, Seam};
use dna_shell::workbook::strip::{
    self, ARRANGE, Figure, HIDE, RESET, SHOW, SelectionFigures, StripItem, StripLayout, uncovered_refusal,
};
use leptos::prelude::*;
use serde_json::{Value, json};

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

mod page;
use page::Page;

fn run(page: &Page, command: &str, args: Value) -> Result<(), CommandError> {
    let ran = page.session.run(&Invocation { command: CommandId::from(command), args });
    page.settle();
    ran
}

fn now(page: &Page) -> Option<StripLayout> {
    strip::layout(page.session, &page.session.view())
}

fn show(page: &Page, view: &str) {
    page.session.show(ViewId(view.into()));
    page.settle();
}

fn select(page: &Page, first: Key, last: Key) {
    let mut selection = page.session.selection().expect("a selection");
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, last)] };
    selection.active = Some(first);
    page.session.select(selection);
    page.settle();
}

fn submit(page: &Page, changes: Vec<Change>) {
    let stamp = page.session.stamp().unwrap();
    page.session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes,
    });
    page.settle();
    assert_eq!((page.session.seam(), page.session.last_refusal()), (Seam::Idle, None));
}

/// 1, 2 and 6 in A1:A3, of which A1 takes whole numbers to 10.
fn open() -> Page {
    let page = Page::from_workbook(
        HostSession::open(std::sync::Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap(),
    );
    let numbers = [(1, "1"), (2, "2"), (3, "6")]
        .map(|(row, text)| Change::Model(ModelChange::Enter { at: page.at(row, 1), text: text.into(), over: false }));
    submit(&page, numbers.into());
    submit(&page, vec![Change::Model(ModelChange::SetValidationRule {
        selected: Area(page.at(1, 1), page.at(1, 1)),
        rule: Box::new(ValidationRule {
            allow: ValidationAllow::WholeNumber,
            operator: ValidationOperator::Between,
            first: "1".into(),
            second: "10".into(),
            ..ValidationRule::default()
        }),
    })]);
    page
}

fn texts(shown: Option<Vec<(Figure, String)>>) -> Vec<(Figure, String)> {
    shown.unwrap_or_default()
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ukty1__figures_take_the_order_asked_for_and_follow_the_selection_over_one_watch() {
    let page = open();
    let session = page.session;
    show(&page, "app");
    assert_eq!(now(&page), Some(StripLayout::general()));
    run(&page, ARRANGE, json!({ "figures": ["sum", "minimum", "average"] })).unwrap();
    let layout = now(&page).unwrap();
    assert_eq!(layout.figures, [Figure::Sum, Figure::Minimum, Figure::Average]);
    assert_eq!(layout.items, StripLayout::general().items);

    let idle = session.open_watches();
    let owners = [Owner::new(), Owner::new()];
    let reads = [&owners[0], &owners[1]].map(|owner| owner.with(|| SelectionFigures::read(session)));
    assert_eq!(reads[0].shown(&layout.figures), None, "one cell has no figures");
    assert_eq!(session.open_watches(), idle);
    select(&page, page.at(1, 1), page.at(3, 1));
    for read in reads {
        read.shown(&layout.figures);
    }
    page.settle();
    let expected = |sum: &str, min: &str, average: &str| {
        vec![(Figure::Sum, sum.to_owned()), (Figure::Minimum, min.to_owned()), (Figure::Average, average.to_owned())]
    };
    for read in reads {
        assert_eq!(texts(read.shown(&layout.figures)), expected("9", "1", "3"));
    }
    assert_eq!(session.open_watches(), idle + 1);

    select(&page, page.at(2, 1), page.at(3, 1));
    reads[0].shown(&layout.figures);
    page.settle();
    assert_eq!(texts(reads[1].shown(&layout.figures)), expected("8", "2", "4"));
    assert_eq!(session.open_watches(), idle + 1);

    // The strip that goes last takes the watch with it.
    owners[0].cleanup();
    assert_eq!(session.open_watches(), idle + 1);
    owners[1].cleanup();
    assert_eq!(session.open_watches(), idle);
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ukty1__a_view_orders_and_hides_its_strip_and_classic_keeps_excels() {
    let page = open();
    let classic = now(&page);
    assert_eq!(classic, Some(StripLayout::classic()));
    // Excel's items stay; its figures are the person's, in Excel's order.
    assert!(run(&page, ARRANGE, json!({ "items": ["mode"] })).is_err());
    assert!(run(&page, HIDE, json!(null)).is_err());
    run(&page, ARRANGE, json!({ "figures": ["sum", "count"] })).unwrap();
    assert_eq!(now(&page).unwrap().figures, [Figure::Count, Figure::Sum]);

    show(&page, "app");
    run(&page, ARRANGE, json!({ "items": ["figures", "errors", "mode"], "figures": ["maximum"] })).unwrap();
    let own = now(&page).unwrap();
    assert_eq!(own.items, [StripItem::Figures, StripItem::Errors, StripItem::Mode]);
    for (args, reason) in [
        (json!({ "items": ["mode", "mode"] }), "mode is listed twice"),
        (json!({ "items": ["clock"] }), "arguments.items[0] is not one of the allowed values"),
        (json!({ "figures": ["median"] }), "arguments.figures[0] is not one of the allowed values"),
    ] {
        let refused = run(&page, ARRANGE, args).unwrap_err();
        assert!(format!("{refused:?}").contains(reason), "{refused:?}");
    }
    assert_eq!(now(&page).as_ref(), Some(&own));
    run(&page, HIDE, json!(null)).unwrap();
    assert_eq!(now(&page), None);

    // Classic is as it was left, and so is this view.
    show(&page, "classic");
    let mut expected = StripLayout::classic();
    expected.figures = vec![Figure::Count, Figure::Sum];
    assert_eq!(now(&page), Some(expected));
    show(&page, "app");
    assert_eq!(now(&page), None);
    run(&page, SHOW, json!(null)).unwrap();
    assert_eq!(now(&page), Some(own));
    run(&page, RESET, json!(null)).unwrap();
    assert_eq!(now(&page), Some(StripLayout::general()));
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ukty1__a_failed_edit_explains_itself_when_no_strip_shows_notices() {
    let page = open();
    let session = page.session;
    select(&page, page.at(1, 1), page.at(1, 1));
    let fail = || {
        assert!(page.press("4", Focus::Stage));
        session.edit_text("42".into());
        page.press("Enter", Focus::Editor);
        page.settle();
        assert!(matches!(session.last_refusal(), Some(Refusal::Validation { .. })), "{:?}", session.last_refusal());
    };
    // A strip with the notice item has it.
    let strip = Owner::new();
    strip.with(|| strip::claim_notice(session));
    fail();
    assert!(session.notice().contains("data validation restrictions"), "{}", session.notice());
    assert_eq!(uncovered_refusal(session), None);
    // Without one the shell says it.
    strip.cleanup();
    assert_eq!(uncovered_refusal(session), Some(session.notice()));
    // It goes with the refusal, and an ordinary notice is not worth the overlay.
    assert!(page.press("Escape", Focus::Editor));
    page.settle();
    let workbook = session.stamp().unwrap().workbook;
    session.operate(Operation::SetWorksheetZoom { workbook, sheet: page.sheet, percent: 90 }, Some("Zoomed".into()));
    page.settle();
    assert_eq!(session.notice(), "Zoomed");
    assert_eq!(uncovered_refusal(session), None);
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ukty1__zoom_belongs_to_the_active_sheet_and_the_strip_is_a_block() {
    let page = open();
    let session = page.session;
    let workbook = session.stamp().unwrap().workbook;
    session.operate(Operation::SetWorksheetZoom { workbook, sheet: page.sheet, percent: 150 }, None);
    page.settle();
    let Live::Ready(geometry) = session.worksheet_geometry() else { panic!("the active sheet's geometry") };
    assert_eq!(geometry.body.zoom, 150);

    let spec = strip::block_spec();
    assert_eq!(session.blocks().get(strip::BLOCK), Some(&spec));
    let check = |props: Value| {
        let document = serde_json::from_value(json!({
            "schema": "dna.page/1", "title": "Strip", "root": { "kind": "stack", "children": [
                { "kind": "part", "id": "strip", "component": strip::BLOCK, "props": props },
            ] }
        }))
        .unwrap();
        session.validate_page(&document)
    };
    assert_eq!(check(json!({})), Ok(()));
    assert_eq!(check(json!({ "items": ["figures", "zoom-level"], "figures": ["count"] })), Ok(()));
    assert_eq!(
        check(json!({ "items": ["figures", "clock"] })),
        Err("root.children[0].props.items · Page part strip · items[1] is not one of the allowed values".into())
    );
}

/// A view that declares what Classic declares, under another name, and one that places nothing.
struct Declared(&'static str, dna_kit::ViewLayout);

impl dna_kit::View for Declared {
    fn spec(&self) -> dna_kit::ViewSpec {
        dna_kit::ViewSpec { id: ViewId(self.0.into()), title: "Declared".into(), profile: "excel-365-win-en-us".into() }
    }
    fn layout(&self) -> dna_kit::ViewLayout {
        self.1
    }
    fn mount(&self, _: dna_kit::Session) -> dna_kit::MountedView {
        dna_kit::MountedView::exact(())
    }
}

const LEDGER: dna_kit::ViewLayout = dna_kit::ViewLayout {
    stage: &["grid", "chart-sheet"],
    strip: dna_kit::StripContents::Excel,
    contributions: &[dna_kit::Contribution { command: "sheet.rename", label: "Rename Sheet" }],
    ribbon: false,
    own_entry: false,
};

fn declared(install: impl FnOnce(&mut dna_kit::Registry)) -> Page {
    Page::with_registry(
        HostSession::open(std::sync::Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap(),
        install,
    )
}

/// Native-only: it runs the views against a real host session.
#[test]
fn dc_e65oi__the_shell_reads_a_views_declared_layout_and_never_its_name() {
    let page = declared(|registry| {
        dna_view_classic::install(registry);
        registry.view(Declared("custom.ledger", LEDGER));
        registry.view(Declared("custom.plain", dna_kit::ViewLayout::default()));
    });
    let session = page.session;
    assert_eq!(session.context().blocks, ["grid", "chart-sheet", "print-preview"]);
    assert_eq!(session.layout().strip, dna_kit::StripContents::Excel);
    assert!(session.layout().ribbon);

    // The same declaration under another name gets Excel's strip, the tab actions and the worksheet condition.
    show(&page, "custom.ledger");
    assert_eq!(session.layout(), LEDGER.into());
    assert_eq!(session.context().blocks, ["grid", "chart-sheet"]);
    assert_eq!(now(&page), Some(StripLayout::classic()));
    assert!(run(&page, HIDE, json!(null)).is_err(), "a view with Excel's strip keeps it");
    assert!(run(&page, ARRANGE, json!({ "items": ["mode"] })).is_err());
    run(&page, "sheet.rename", json!(null)).expect("a view that places the worksheet renames a sheet");
    page.press("Escape", Focus::Stage);
    page.settle();

    // A view that declares nothing gets the general strip and no worksheet condition, so no tab actions.
    show(&page, "custom.plain");
    assert_eq!(session.layout(), dna_kit::ViewLayout::default().into());
    assert!(session.context().blocks.is_empty());
    assert_eq!(now(&page), Some(StripLayout::general()));
    assert!(run(&page, "sheet.rename", json!(null)).is_err());
    run(&page, HIDE, json!(null)).unwrap();
    assert_eq!(now(&page), None);
    assert_eq!(session.layout_of(&ViewId("nobody".into())), dna_kit::ViewLayout::default().into());
}

/// Native-only: it installs a registry into a real session.
#[test]
#[should_panic(expected = "view custom.wrong places sheet-tabs, which is not an installed stage block")]
fn dc_e65oi__a_view_cannot_declare_a_stage_block_that_is_not_one() {
    declared(|registry| {
        dna_view_classic::install(registry);
        registry.view(Declared("custom.wrong", dna_kit::ViewLayout { stage: &["sheet-tabs"], ..Default::default() }));
    });
}

/// Native-only: it runs the views against a real host session.
#[test]
fn dc_e65oi__the_worksheets_commands_are_registered_once_and_follow_the_block() {
    let page = declared(|registry| {
        dna_view_classic::install(registry);
        dna_view_app::install(registry);
        registry.view(Declared("custom.ledger", dna_kit::ViewLayout { stage: &["grid", "print-preview"], ..LEDGER }));
    });
    let session = page.session;
    let table = session.command_descriptors();
    let when = |id: &str| table.iter().find(|command| command.id == id).unwrap_or_else(|| panic!("{id}")).enabled_when.clone();
    // Cells, paste, the cell dialogs and printing ask for their block; only Classic's own command names Classic.
    for id in ["grid.edit-cell", "grid.bold", "classic.format-painter", "classic.format-cells"] {
        assert!(when(id).starts_with("block:grid"), "{id}: {}", when(id));
    }
    assert!(when("classic.print-preview").starts_with("block:print-preview"), "{}", when("classic.print-preview"));
    let classic: Vec<_> = table.iter().filter(|command| command.enabled_when.contains("view:classic"))
        .map(|command| command.id.as_str()).collect();
    assert_eq!(classic, ["classic.key-tips"]);

    // A sheet without content has no page to preview.
    submit(&page, vec![Change::Model(ModelChange::Enter { at: page.at(1, 1), text: "1".into(), over: false })]);
    // The same key and the same command work in Classic and in a second view that places the worksheet.
    for view in ["classic", "custom.ledger"] {
        show(&page, view);
        assert!(page.press("F2", Focus::Stage), "{view}");
        assert_eq!(session.mode(), dna_kit::InputMode::Edit, "{view}");
        assert!(page.press("Escape", Focus::Stage));
        run(&page, "grid.bold", json!(null)).unwrap_or_else(|refused| panic!("{view}: {refused:?}"));
        run(&page, "grid.bold", json!(null)).unwrap();
        run(&page, "classic.print-preview", json!(null)).unwrap_or_else(|refused| panic!("{view}: {refused:?}"));
        assert!(dna_grid::printing::is_open(session), "{view}");
        assert!(page.press("Escape", Focus::Stage));
        assert!(!dna_grid::printing::is_open(session), "{view}: Escape closes the preview without the view's help");
    }

    // A page-only layout has no worksheet command and typing on its stage starts no entry.
    show(&page, "app");
    let model = session.stamp().unwrap().model;
    for id in ["grid.edit-cell", "grid.bold", "classic.print-preview", "classic.format-painter"] {
        assert!(matches!(run(&page, id, json!(null)), Err(CommandError::NotNow(_))), "{id}");
    }
    assert!(!page.press("F2", Focus::Stage));
    page.press("7", Focus::Stage);
    assert_eq!(session.mode(), dna_kit::InputMode::Ready);
    assert_eq!(session.stamp().unwrap().model, model);
}
