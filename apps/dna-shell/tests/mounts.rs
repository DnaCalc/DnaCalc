//! U0.15e (dc-ci23s): pages, side panels and dialogs mounted from the registry, against the real workbook
//! service and without the App view.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key};
use calc_skin::{
    AnchorId, Batch, Bound, Change, InputPolicy, ModelChange, Page as Document, PageNode, PageSchema,
    PresentationChange, Refusal, SelectionCause, SourceRef, ValidationAllow, ValidationOperator, ValidationRule,
};
use dna_kit::commands::{CommandError, CommandId};
use dna_kit::dock::{self, DockSide};
use dna_kit::page::{PageAccess, PageInput, input};
use dna_kit::{Focus, Invocation, PageSpec, Seam, Session, dialog};
use leptos::prelude::*;
use serde_json::json;
use std::num::NonZeroU128;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

mod page;
use page::Page;

fn book() -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
        .unwrap()
}

fn bound(row: u32) -> Bound {
    Bound { anchor: AnchorId(NonZeroU128::new(u128::from(row)).unwrap()), address: format!("Sheet1!A{row}") }
}

/// A page with an input at A1 and one at A2.
fn document(input: InputPolicy) -> Document {
    let field = |row: u32| PageNode::Part {
        id: format!("field-{row}"),
        component: "input".into(),
        bind: [("value".into(), bound(row))].into(),
        props: Default::default(),
    };
    Document {
        schema: PageSchema::V1,
        title: "Planning".into(),
        input,
        root: PageNode::Stack { children: vec![field(1), field(2)] },
    }
}

fn spec(id: &str, access: PageAccess, policy: InputPolicy) -> PageSpec {
    PageSpec { id: id.into(), title: id.into(), access, load: Rc::new(move |_| Ok(document(policy))) }
}

/// Classic and Inspector with three registered pages. A1 and A2 are bound, and A1 takes whole numbers to 10.
fn open() -> Page {
    let page = Page::with_registry(book(), |registry| {
        dna_view_classic::install(registry);
        dna_view_inspector::install(registry);
        registry.page(spec("planning", PageAccess::Input, InputPolicy::Live));
        registry.page(spec("together", PageAccess::Input, InputPolicy::Batched));
        registry.page(spec("reading", PageAccess::Read, InputPolicy::Live));
    });
    let area = |row| Area(page.at(row, 1), page.at(row, 1));
    submit(&page, (1..=2).map(|row| Change::Presentation(PresentationChange::Bind {
        anchor: bound(row).anchor,
        source: SourceRef::Cells { sheet: page.sheet, areas: vec![area(row)] },
    })).collect());
    let rule = ValidationRule {
        allow: ValidationAllow::WholeNumber,
        operator: ValidationOperator::Between,
        first: "1".into(),
        second: "10".into(),
        ..ValidationRule::default()
    };
    submit(&page, vec![Change::Model(ModelChange::SetValidationRule { selected: area(1), rule: Box::new(rule) })]);
    page
}

fn submit(page: &Page, changes: Vec<Change>) {
    let stamp = page.session.stamp().unwrap();
    page.session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Prepare".into()),
        changes,
    });
    page.settle();
    assert_eq!((page.session.seam(), page.session.last_refusal()), (Seam::Idle, None));
}

fn run(page: &Page, command: &str, args: serde_json::Value) -> Result<(), CommandError> {
    let ran = page.session.run(&Invocation { command: CommandId::from(command), args });
    page.settle();
    ran
}

fn history(page: &Page) -> (usize, usize) {
    page.host.with_session(SelectionCause::History, |book| book.history_depth())
}

/// Mounts a registered page as its panel does, for the life of the owner that comes back.
fn mounted(session: Session, id: &str, access: PageAccess, policy: InputPolicy) -> (Owner, Option<PageInput>) {
    let owner = Owner::new();
    let handle = owner.with(|| input::open(session, &format!("panel:{id}"), &document(policy), access));
    (owner, handle)
}

fn side(session: Session, id: &str) -> Option<DockSide> {
    dock::placed(session, id).map(|placed| placed.side)
}

/// Native-only: writes through the workbook service.
#[test]
fn dc_ci23s__a_registered_page_validates_and_applies_a_field_without_the_app_view() {
    let page = open();
    let session = page.session;
    assert!(page.registry.views().iter().all(|view| view.id.0 != "app"));
    let depth = history(&page).0;
    run(&page, "panel.planning", json!(null)).unwrap();
    assert_eq!(side(session, "planning"), Some(DockSide::Right));
    let (_mount, handle) = mounted(session, "planning", PageAccess::Input, InputPolicy::Live);
    assert!(handle.is_some());
    let at = json!("panel:planning");

    // The workbook's rule refuses the value, nothing changes, and what was typed stays to be corrected.
    run(&page, input::DRAFT, json!({ "place": at, "source": bound(1), "text": "42" })).unwrap();
    run(&page, input::COMMIT, json!({ "place": at, "source": bound(1) })).unwrap();
    assert!(matches!(session.last_refusal(), Some(Refusal::Validation { .. })), "{:?}", session.last_refusal());
    assert_eq!((page.shown(page.at(1, 1)), history(&page).0), (String::new(), depth));
    assert!(input::pending(session, "panel:planning"));

    run(&page, input::DRAFT, json!({ "place": at, "source": bound(1), "text": "7" })).unwrap();
    run(&page, input::COMMIT, json!({ "place": at, "source": bound(1) })).unwrap();
    assert_eq!((page.shown(page.at(1, 1)), history(&page).0), ("7".into(), depth + 1));
    assert!(!input::pending(session, "panel:planning"));

    // A source the page does not take input at is refused, whoever asks.
    let other = json!({ "place": at, "source": bound(3), "text": "1" });
    assert!(run(&page, input::DRAFT, other).is_err());
}

/// Native-only: writes through the workbook service.
#[test]
fn dc_ci23s__a_read_only_panel_refuses_the_write_the_other_page_makes() {
    let page = open();
    let session = page.session;
    run(&page, "panel.reading", json!(null)).unwrap();
    let (_mount, handle) = mounted(session, "reading", PageAccess::Read, InputPolicy::Live);
    assert!(handle.is_none(), "a page opened to read gets no input");
    let before = (session.stamp(), history(&page));
    for (command, args) in [
        (input::DRAFT, json!({ "place": "panel:reading", "source": bound(2), "text": "7" })),
        (input::COMMIT, json!({ "place": "panel:reading", "source": bound(2) })),
        (input::APPLY, json!({ "place": "panel:reading" })),
        // A page that is registered to write and is not open does not write either.
        (input::DRAFT, json!({ "place": "panel:planning", "source": bound(2), "text": "7" })),
    ] {
        assert!(matches!(run(&page, command, args), Err(CommandError::Refused(_))), "{command}");
    }
    assert_eq!((session.stamp(), history(&page)), before);
    assert_eq!(input::held(session), (1, 0));
}

/// Native-only: writes through the workbook service.
#[test]
fn dc_ci23s__a_batched_page_applies_its_fields_as_one_change() {
    let page = open();
    let session = page.session;
    let depth = history(&page).0;
    let (_mount, _) = mounted(session, "together", PageAccess::Input, InputPolicy::Batched);
    for (row, text) in [(1, "3"), (2, "four")] {
        run(&page, input::DRAFT, json!({ "place": "panel:together", "source": bound(row), "text": text })).unwrap();
        run(&page, input::COMMIT, json!({ "place": "panel:together", "source": bound(row) })).unwrap();
    }
    assert_eq!(history(&page).0, depth, "Enter in a field waits for Apply");
    run(&page, input::APPLY, json!({ "place": "panel:together" })).unwrap();
    assert_eq!((page.shown(page.at(1, 1)), page.shown(page.at(2, 1))), ("3".into(), "four".into()));
    assert_eq!(history(&page).0, depth + 1);
    assert_eq!(input::held(session).1, 0);
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ci23s__a_panel_moves_to_the_bottom_with_its_draft_and_loses_it_when_it_closes() {
    let page = open();
    let session = page.session;
    run(&page, "panel.planning", json!(null)).unwrap();
    let (right, _) = mounted(session, "planning", PageAccess::Input, InputPolicy::Live);
    run(&page, input::DRAFT, json!({ "place": "panel:planning", "source": bound(2), "text": "kept" })).unwrap();

    run(&page, dock::PLACE, json!({ "panel": "planning", "side": "bottom" })).unwrap();
    assert_eq!(side(session, "planning"), Some(DockSide::Bottom));
    right.cleanup();
    drop(right);
    let (bottom, _) = mounted(session, "planning", PageAccess::Input, InputPolicy::Live);
    assert!(input::pending(session, "panel:planning"));

    run(&page, dock::CLOSE, json!({ "panel": "planning" })).unwrap();
    assert_eq!(side(session, "planning"), None);
    bottom.cleanup();
    assert_eq!(input::held(session), (0, 0));

    // Inspector moves by the same commands as by its own.
    run(&page, "inspector.dock", json!(null)).unwrap();
    run(&page, dock::PLACE, json!({ "panel": "inspector.trace", "side": "bottom" })).unwrap();
    assert_eq!(side(session, "inspector.trace"), Some(DockSide::Bottom));
    run(&page, "inspector.dock-side", json!(null)).unwrap();
    assert_eq!(side(session, "inspector.trace"), Some(DockSide::Right));
    run(&page, "inspector.dock", json!(null)).unwrap();
    assert_eq!(side(session, "inspector.trace"), None);

    for args in [
        json!({ "panel": "selection-pane", "side": "bottom" }),
        json!({ "panel": "nowhere", "side": "bottom" }),
        json!({ "panel": "planning", "side": "left" }),
    ] {
        assert!(run(&page, dock::PLACE, args.clone()).is_err(), "{args}");
    }
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ci23s__escape_away_from_a_field_keeps_its_draft_and_an_open_review_comes_first() {
    let page = open();
    let session = page.session;
    // Nothing focused: the draft stays when Escape is pressed.
    let (_mount, _) = mounted(session, "planning", PageAccess::Input, InputPolicy::Live);
    let draft = || {
        run(&page, input::DRAFT, json!({ "place": "panel:planning", "source": bound(2), "text": "new" })).unwrap();
    };
    draft();
    assert!(page.press("Escape", Focus::Stage));
    assert!(input::pending(session, "panel:planning"));

    // A change that waits for review keeps the page from writing past it.
    let stamp = session.stamp().unwrap();
    session.submit_for_review(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Waiting".into()),
        changes: vec![Change::Model(ModelChange::Enter { at: page.at(5, 5), text: "1".into(), over: false })],
    });
    page.settle();
    assert!(!matches!(session.seam(), Seam::Idle));
    let commit = json!({ "place": "panel:planning", "source": bound(2) });
    assert!(run(&page, input::COMMIT, commit.clone()).is_err());
    assert_eq!(page.shown(page.at(2, 1)), "");
    session.cancel();
    page.settle();
    run(&page, input::COMMIT, commit).unwrap();
    assert_eq!(page.shown(page.at(2, 1)), "new");
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ci23s__a_dialog_cancels_without_a_change_and_does_not_outlive_its_view_or_workbook() {
    let page = open();
    page.offer_inspector_view();
    let session = page.session;
    let before = (session.stamp(), history(&page), session.open_watches());
    let open = || {
        assert!(page.press("Ctrl+1", Focus::Stage));
        assert_eq!(dialog::open(session), Some("format-cells"));
    };
    open();
    session.command(dialog::CANCEL).unwrap();
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!((session.stamp(), history(&page), session.open_watches()), before);

    open();
    session.show(calc_skin::ViewId("inspector".into()));
    page.settle();
    assert_eq!(dialog::open(session), None);
    session.show(calc_skin::ViewId("classic".into()));
    page.settle();
    assert_eq!(dialog::open(session), None);
    assert_eq!(session.open_watches(), before.2);

    open();
    session.open("Other.xlsx".into(), blank_package());
    page.settle();
    assert!(dialog::close_left(session));
    assert_eq!(dialog::open(session), None);
    assert!(!dialog::close_left(session));
}

/// Native-only: opens the real workbook service.
#[test]
fn dc_ci23s__what_was_typed_or_docked_for_one_workbook_is_not_there_in_the_next() {
    let page = open();
    let session = page.session;
    let (_mount, _) = mounted(session, "planning", PageAccess::Input, InputPolicy::Live);
    run(&page, input::DRAFT, json!({ "place": "panel:planning", "source": bound(2), "text": "old" })).unwrap();
    assert!(input::pending(session, "panel:planning"));
    session.open("Other.xlsx".into(), blank_package());
    page.settle();
    assert!(!input::pending(session, "panel:planning"));
    run(&page, input::COMMIT, json!({ "place": "panel:planning", "source": bound(2) })).unwrap();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    assert_eq!(page.shown(Key(sheet.0, sheet.1, 2, 1)), "");
}

/// Native-only: builds a registry, which the shell does natively and on the page alike.
#[test]
#[should_panic(expected = "keeps for itself")]
fn dc_ci23s__a_page_cannot_take_the_name_of_the_review() {
    dna_kit::Registry::default().page(spec("review", PageAccess::Read, InputPolicy::Live));
}

/// Native-only: writes through the workbook service.
#[test]
fn dc_1eqyi__a_page_input_bound_to_a_name_changes_the_name_and_what_reads_it() {
    use calc_skin::{NameChange, NameScope, query};
    let named = |id: u128, name: &str| Bound { anchor: AnchorId(NonZeroU128::new(id).unwrap()), address: name.into() };
    let rate = named(7, "Rate");
    let tax = named(8, "Tax");
    let document = {
        let part = |id: &str, component: &str, bound: &Bound| PageNode::Part {
            id: id.into(),
            component: component.into(),
            bind: [("value".into(), bound.clone())].into(),
            props: Default::default(),
        };
        let (rate, tax) = (rate.clone(), tax.clone());
        move || Document {
            schema: PageSchema::V1,
            title: "Rates".into(),
            input: InputPolicy::Live,
            root: PageNode::Stack { children: vec![part("rate", "input", &rate), part("tax", "value", &tax)] },
        }
    };
    let page = Page::with_registry(book(), {
        let document = document.clone();
        move |registry| {
            dna_view_classic::install(registry);
            registry.page(PageSpec {
                id: "rates".into(), title: "Rates".into(), access: PageAccess::Input,
                load: Rc::new(move |_| Ok(document())),
            });
        }
    });
    let session = page.session;
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    let bind = |bound: &Bound| Change::Presentation(PresentationChange::Bind {
        anchor: bound.anchor,
        source: SourceRef::Name { scope: NameScope::Workbook, name: bound.address.clone() },
    });
    // Each in a change of its own: dc-62ywo.
    submit(&page, vec![define("Rate", "=0.15")]);
    submit(&page, vec![define("Tax", "=Rate*100")]);
    submit(&page, vec![Change::Model(ModelChange::Enter { at: page.at(3, 1), text: "=Tax".into(), over: false })]);
    submit(&page, vec![bind(&rate), bind(&tax)]);
    assert_eq!(page.shown(page.at(3, 1)), "15");

    let facts = |bound: &Bound| {
        use calc_skin::{WorkbookPort, query::Query};
        let asked = query::BoundInput { bound: bound.clone() };
        query::BoundInput::decode(page.port.ask(asked.request(), page::BUDGET).unwrap()).unwrap().body
    };
    assert_eq!(facts(&rate), query::BoundInputFacts { input: "0.15".into(), writable: true });
    assert_eq!(facts(&tax), query::BoundInputFacts { input: "=Rate*100".into(), writable: false });

    let owner = Owner::new();
    let handle = owner.with(|| input::open(session, "panel:rates", &document(), PageAccess::Input));
    assert!(handle.is_some());
    let depth = history(&page).0;
    run(&page, input::DRAFT, json!({ "place": "panel:rates", "source": rate, "text": "0.2" })).unwrap();
    run(&page, input::COMMIT, json!({ "place": "panel:rates", "source": rate })).unwrap();
    assert_eq!(session.last_refusal(), None);
    // One step of history, the name holds the entry, and the cell that reads the other name follows.
    assert_eq!((history(&page).0, facts(&rate).input, page.shown(page.at(3, 1))), (depth + 1, "0.2".into(), "20".into()));
    assert!(!input::pending(session, "panel:rates"));
    // The page takes no input at the name that is a formula.
    assert!(run(&page, input::DRAFT, json!({ "place": "panel:rates", "source": tax, "text": "7" })).is_err());
}
