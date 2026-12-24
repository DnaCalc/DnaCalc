//! U0.23 (dc-vvu5q): what a workbook suggests of a window is offered, tried on and kept only on the person's
//! word, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{Arrangement, SelectionCause, ViewId, ViewManifest};
use dna_kit::arrange::{self, Startup, suggest};
use dna_kit::commands::{CommandId, Invocation};
use dna_kit::{DockSide, Focus, Session, Slot, dock};
use dna_skin_runtime::workspace::{Deployment, DeploymentSchema, SettingsStore, Workspace};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

#[derive(Clone, Default)]
struct Store(Rc<RefCell<Option<String>>>);

impl SettingsStore for Store {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, source: &str) -> Result<(), String> {
        self.0.replace(Some(source.into()));
        Ok(())
    }
}

fn start(deployment: Option<Deployment>, store: &Store) -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    Page::started(
        book,
        |registry| {
            dna_view_classic::install(registry);
            dna_view_inspector::install(registry);
            dna_view_map::install(registry);
            dna_view_app::install(registry);
            dna_view_custom::install(registry);
        },
        Startup { deployment: Ok(deployment), settings: Some(Box::new(store.clone())), close: None },
    )
}

fn sheet(id: &str, name: &str, runs: &str) -> ViewManifest {
    serde_json::from_value(json!({
        "schema": "dna.view/1", "id": id, "name": name, "stage": { "id": "main", "block": "grid" },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": [
            { "chord": "Ctrl+J", "when": "mode:ready", "command": "skin.go" },
        ] },
        "commands": [{ "id": "skin.go", "label": "Go", "steps": [[runs, null]] }],
    }))
    .unwrap()
}

fn chosen(views: &[&str]) -> Arrangement {
    let views: Vec<ViewId> = views.iter().map(|id| ViewId((*id).into())).collect();
    let first = views[0].clone();
    Arrangement::chosen(views, first)
}

const APP: &str = r#"{"schema":"dna.page/1","title":"Planner","root":{"kind":"Stack","children":[]}}"#;

/// A workbook with these documents, by tag, schema and body, and perhaps an old preference.
fn book(preferred: Option<&str>, documents: &[(&str, u32, String)]) -> Vec<u8> {
    let ns = "urn:dnacalc:views:v1";
    let prefs = preferred.map(|view| format!(r#"<prefs preferred="{view}"/>"#)).unwrap_or_default();
    let documents: String = documents.iter().enumerate().map(|(index, (tag, schema, body))| format!(
        r#"<decl id="00000000-0000-0000-0000-0000000000{:02}" view="{tag}" schema="{schema}"><![CDATA[{body}]]></decl>"#, index + 1,
    )).collect();
    let content = format!(r#"<dnaViews xmlns="{ns}" version="1">{prefs}<decls>{documents}</decls></dnaViews>"#);
    calc_doc::write_session(&calc_doc::SessionFile {
        sheet: "Loan".into(),
        formula: None,
        constants: Vec::new(),
        custom: Some(calc_doc::CustomXmlItem { namespace: ns.into(), content: content.into_bytes() }),
        date_1904: false,
        cached: None,
        vba: None,
        look: None,
    })
    .unwrap()
}

fn text(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

fn open(page: &Page, bytes: Vec<u8>) {
    page.session.open("Planner.xlsx".into(), bytes);
    page.settle();
}

fn saved(page: &Page) -> Vec<u8> {
    page.host.with_session(SelectionCause::Open, |workbook| {
        let mut bytes = Vec::new();
        workbook.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    })
}

fn run(page: &Page, command: &'static str) {
    page.session.command(command).unwrap_or_else(|error| panic!("{command}: {error:?}"));
    page.settle();
}

fn first(session: Session) -> Option<String> {
    suggest::offer(session).map(|offer| offer.unwrap().suggestion.arrangement.first.0)
}

/// Native-only: opens and saves workbooks through the real workbook service.
#[test]
fn dc_vvu5q__a_preferred_app_is_tried_discarded_and_kept() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    let bytes = book(Some("app"), &[("app", 1, APP.into())]);
    open(&page, bytes.clone());
    assert_eq!((session.view().0.as_str(), first(session)), ("classic", Some("app".into())));

    // The window as it was: another view beside the stage with the focus, and a panel at the bottom.
    session.open_companion(ViewId("map".into())).unwrap();
    session.focus_slot(Slot::Stage);
    dock::place(session, "inspector.trace", Some(DockSide::Bottom));
    let before = (session.arrangement(), session.stamp(), dock::placed(session, "inspector.trace"));
    run(&page, "arrange.try-suggestion");
    assert_eq!((session.view().0.as_str(), session.staged(Slot::Companion)), ("app", None));
    assert_eq!(first(session), None, "what is tried is not offered as well");
    dock::place(session, "inspector.trace", None);
    assert!(arrange::choose(session, None).is_err(), "the settings wait for the trial");
    page.press("Escape", Focus::Stage);
    assert_eq!((session.arrangement(), session.stamp(), dock::placed(session, "inspector.trace")), before);
    assert_eq!((session.staged(Slot::Stage).unwrap().0, session.staged(Slot::Companion)), ("classic".into(), Some(ViewId("map".into()))));
    assert_eq!(session.focused_slot(), Slot::Stage);
    assert_eq!((first(session), store.0.borrow().clone()), (None, None), "no means no, and nothing was saved");

    // The next opening asks again. A personal copy then opens App, for this workbook and any other.
    session.close_companion();
    open(&page, bytes.clone());
    run(&page, "arrange.try-suggestion");
    run(&page, "arrange.keep-suggestion-for-me");
    assert_eq!((session.view().0.as_str(), suggest::trial(session)), ("app", None));
    let kept = Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap().arrangement.unwrap();
    assert_eq!((kept.first.0.as_str(), kept.configure), ("app", true));
    let next = start(None, &store);
    open(&next, bytes);
    assert_eq!((next.session.view().0.as_str(), first(next.session)), ("app", None));
    assert!(next.session.command("view.classic").is_ok());
}

/// Native-only: opens and saves workbooks through the real workbook service.
#[test]
fn dc_vvu5q__keeping_for_the_file_changes_its_presentation_and_undo_restores_it() {
    let page = start(None, &Store::default());
    let session = page.session;
    open(&page, book(Some("app"), &[("app", 1, APP.into())]));
    let (before, old) = (session.stamp().unwrap(), session.view_part());
    run(&page, "arrange.try-suggestion");
    run(&page, "arrange.keep-suggestion-for-file");
    let after = session.stamp().unwrap();
    assert!(after.view > before.view && after.model == before.model);
    assert!(suggest::trial(session).unwrap().in_file);
    let explicit = saved(&page);
    run(&page, "edit.undo");
    let (dna_kit::Live::Ready(now), dna_kit::Live::Ready(then)) = (session.view_part(), old) else { panic!("the part is here") };
    assert_eq!(now.body, then.body);
    // The workbook no longer says what was tried, so a late yes does not save it.
    run(&page, "arrange.discard-suggestion");
    // A recipient is offered the explicit statement, and decides.
    let theirs = Store::default();
    let recipient = start(None, &theirs);
    open(&recipient, explicit);
    let offer = suggest::offer(recipient.session).unwrap().unwrap();
    assert_eq!((recipient.session.view().0.as_str(), offer.suggestion.arrangement.first.0.as_str()), ("classic", "app"));
    assert_eq!(*theirs.0.borrow(), None);
    run(&recipient, "arrange.withdraw-suggestion");
    assert_eq!(first(recipient.session), None);
    let dna_kit::Live::Ready(part) = recipient.session.view_part() else { panic!("the part is here") };
    assert_eq!(part.body.documents.len(), 1, "the App page stays");
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_vvu5q__a_workbooks_own_view_stays_apart_from_the_persons() {
    let mine = sheet("custom.ledger", "Mine", "grid.bold");
    let store = Store(Rc::new(RefCell::new(Some(Workspace { revision: 1, views: vec![mine.clone()], ..Workspace::default() }.source()))));
    let page = start(None, &store);
    let session = page.session;
    let theirs = sheet("custom.ledger", "Theirs", "grid.italic");
    let documents = [
        ("arrangement", 1, text(&chosen(&["custom.ledger", "classic"]))),
        ("custom.ledger", 1, text(&theirs)),
    ];
    open(&page, book(None, &documents));
    let offer = suggest::offer(session).unwrap().unwrap();
    assert_eq!((offer.keys, offer.can_try, offer.clashes[0].1.0.as_str()), (1, false, "custom.ledger-2"));
    assert!(session.command("arrange.try-suggestion").is_err());
    session.show(ViewId("custom.ledger".into()));
    assert_eq!(session.view_title(&session.view()), "Mine");
    session.show(ViewId("classic".into()));
    let rename = |id: &str| session.run(&Invocation {
        command: CommandId::new("arrange.rename-suggested-view"), args: json!({ "view": "custom.ledger", "id": id }),
    });
    assert!(rename("custom.ledger").is_err() && rename("Their ledger").is_err());
    rename("custom.theirs").unwrap();
    run(&page, "arrange.try-suggestion");
    assert_eq!(session.view_title(&session.view()), "Theirs");
    // Another workbook ends the trial and leaves nothing of it.
    open(&page, book(None, &[]));
    assert_eq!((suggest::trial(session), session.view().0.as_str()), (None, "classic"));
    assert!(session.view_document(&ViewId("custom.theirs".into())).is_none());
    // Kept for me, both are there.
    open(&page, book(None, &documents));
    rename("custom.theirs").unwrap();
    run(&page, "arrange.try-suggestion");
    run(&page, "arrange.keep-suggestion-for-me");
    let kept = Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap();
    assert_eq!(kept.views, [mine, sheet("custom.theirs", "Theirs", "grid.italic")]);
    assert_eq!(kept.arrangement.unwrap().first.0, "custom.theirs");
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_vvu5q__what_cannot_be_followed_says_why_and_a_lock_says_nothing() {
    let page = start(None, &Store::default());
    let session = page.session;
    let app = || text(&chosen(&["app", "classic"]));
    for (documents, says) in [
        (vec![("arrangement", 2, "{}".into())], "later version"),
        (vec![("arrangement", 1, "{}".into())], "schema"),
        (vec![("arrangement", 1, app()), ("arrangement", 1, app())], "more than one"),
    ] {
        open(&page, book(Some("app"), &documents));
        let reason = suggest::offer(session).unwrap().unwrap_err();
        assert!(reason.contains(says), "{reason}");
        assert_eq!(session.view().0, "classic");
        assert!(session.command("arrange.try-suggestion").is_err());
        // The file keeps what this version cannot read.
        let again = saved(&page);
        run(&page, "arrange.discard-suggestion");
        assert!(suggest::offer(session).is_none());
        open(&page, again);
        assert_eq!(suggest::offer(session).unwrap().unwrap_err(), reason);
    }
    // The workbook changes under the trial: what was seen is not what would be kept.
    open(&page, book(Some("app"), &[("app", 1, APP.into())]));
    run(&page, "arrange.try-suggestion");
    run(&page, "arrange.withdraw-suggestion");
    let refused = suggest::keep_for_me(session).unwrap_err();
    assert!(refused.contains("changed"), "{refused}");
    run(&page, "arrange.discard-suggestion");
    assert_eq!(session.view().0, "classic");

    let held = Deployment {
        schema: DeploymentSchema::V1, revision: "1".into(), arrangement: Some(Arrangement::classic_only()), locked: true,
        bundled_views: Vec::new(), built_in: Vec::new(),
    };
    let kiosk = start(Some(held), &Store::default());
    open(&kiosk, book(Some("app"), &[("app", 1, APP.into())]));
    assert_eq!((kiosk.session.view().0.as_str(), first(kiosk.session)), ("classic", None));
    for command in ["arrange.try-suggestion", "arrange.suggest-my-views"] {
        assert!(kiosk.session.command(command).is_err(), "{command}");
    }
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_vvu5q__the_studio_tries_a_view_on_and_an_author_suggests_theirs() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    let draft = |runs| Invocation {
        command: CommandId::new("studio.try-on"), args: serde_json::to_value(sheet("custom.ledger", "Ledger", runs)).unwrap(),
    };
    session.run(&draft("grid.bold")).unwrap();
    assert_eq!(session.view().0, "custom.ledger");
    // The next state of the draft takes its place; discarding goes back to before the first.
    session.run(&draft("grid.italic")).unwrap();
    run(&page, "arrange.discard-suggestion");
    assert_eq!((session.view().0.as_str(), store.0.borrow().is_none()), ("classic", true));
    session.run(&draft("grid.bold")).unwrap();
    run(&page, "arrange.keep-suggestion-for-me");
    let kept = Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap();
    assert_eq!((kept.views.len(), kept.arrangement), (1, None), "Default offers it already");
    arrange::choose(session, Some(chosen(&["custom.ledger", "classic"]))).unwrap();
    run(&page, "arrange.suggest-my-views");
    assert_eq!(first(session), None, "the author follows it already");
    let recipient = start(None, &Store::default());
    open(&recipient, saved(&page));
    assert_eq!((recipient.session.view().0.as_str(), first(recipient.session)), ("classic", Some("custom.ledger".into())));
    run(&recipient, "arrange.try-suggestion");
    assert_eq!(recipient.session.view_title(&recipient.session.view()), "Ledger");
}
