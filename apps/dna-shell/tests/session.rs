//! The page core against the real workbook service: Classic's commands, the shell's commands,
//! the keymap, the session and `calc-skin-host`, joined by packets as a carrier joins them.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, blank_package};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{Interest, Origin, Packet, SelectionCause, ViewId, WritePolicy, query};
use calc_skin_host::{Connection, SkinHost};
use dna_kit::arrange::suggest;
use dna_kit::commands::CommandError;
use dna_kit::page::blocks::Region;
use dna_kit::{Focus, InputMode, KeyInput, Live, Registry, Seam, Session};
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
mod vba_project;

mod page;
use page::Page;

/// Native-only: holds a real workbook carrier's replies while Classic receives several keys.
#[test]
fn classic_type_ahead_preserves_entries_and_navigation_across_carrier_replies() {
    for (first_commit, destination, end) in [
        ("Enter", (2, 2), (3, 2)),
        ("Tab", (1, 3), (2, 2)),
    ] {
        let page = Page::open();
        page.session.select_cell(page.at(1, 2));
        for key in ["1", first_commit, "2", "Enter"] {
            assert!(page.session.key(
                &KeyInput {
                    key: key.into(),
                    ctrl: false,
                    alt: false,
                    shift: false,
                    meta: false,
                    alt_graph: false,
                    composing: false,
                },
                Focus::Stage,
            ));
        }
        page.settle();
        assert_eq!(page.shown(page.at(1, 1)), "");
        assert_eq!(page.shown(page.at(1, 2)), "1");
        assert_eq!(page.shown(page.at(destination.0, destination.1)), "2");
        assert_eq!(page.session.active(), Some(page.at(end.0, end.1)));
    }
}

/// A carrier that holds packets in both directions: each step of a seeded schedule presses the next
/// key, hands the host one request, lets the host calculate, or hands the page one packet. Between
/// them every ordering a slow carrier can produce while a person types is tried.
struct DelayedCarrier<'a> {
    page: &'a Page,
    to_page: VecDeque<Packet>,
    seed: u64,
}

impl DelayedCarrier<'_> {
    fn roll(&mut self, sides: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % sides
    }

    /// One step of the schedule other than a key: `true` when something moved.
    fn carry(&mut self) -> bool {
        match self.roll(3) {
            0 => {
                let Some(packet) = self.page.sent.borrow_mut().pop_front() else { return false };
                // The wire session answers a request with its reply, then the frames now ready.
                let reply = self.page.port.handle(packet);
                self.to_page.push_back(reply);
                self.to_page.extend(self.page.port.next_packets().unwrap());
                true
            }
            1 => {
                let calculated = self.page.host.advance();
                let ready = self.page.port.next_packets().unwrap();
                let moved = calculated || !ready.is_empty();
                self.to_page.extend(ready);
                moved
            }
            _ => match self.to_page.pop_front() {
                Some(packet) => {
                    self.page.session.deliver(packet);
                    true
                }
                None => false,
            },
        }
    }

    /// A key as the page receives it: the open cell editor takes it first and inserts what the
    /// keymap leaves to it, as the browser's text field does; otherwise the worksheet takes it.
    fn press(&mut self, key: &str) {
        let input = KeyInput {
            key: key.into(),
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
            alt_graph: false,
            composing: false,
        };
        let editor = self.page.session.edit().filter(|edit| edit.surface == dna_kit::EditSurface::Cell);
        let Some(edit) = editor else {
            assert!(self.page.session.key(&input, Focus::Stage), "the worksheet ignored {key}");
            return;
        };
        let end = edit.text.encode_utf16().count();
        if !self.page.session.key_from_editor(&input, None, (end, end), |_| {}) && key.chars().count() == 1 {
            self.page.session.edit_text(format!("{}{key}", edit.text));
        }
    }

    /// Carries everything still in flight.
    fn drain(&mut self) {
        while let Some(packet) = self.to_page.pop_front() {
            self.page.session.deliver(packet);
        }
        self.page.settle();
    }
}

/// Native-only: holds a real workbook carrier's packets at every point of a typed run.
#[test]
fn classic_typing_ahead_of_a_slow_carrier_loses_no_key_and_lands_each_entry_in_its_cell() {
    // Windows, 2026-12-11: at 30 to 80 ms a key A12 showed "67" in Enter mode and refused with
    // "The selection changed during this edit."; everything typed after it was lost.
    let entries = ["12345", "678", "hello", "=A11*2"];
    let keys: Vec<String> = entries.iter()
        .flat_map(|entry| entry.chars().map(String::from).chain([String::from("Enter")]))
        .collect();
    for seed in 1..=400u64 {
        let page = Page::open();
        page.session.select_cell(page.at(11, 1));
        page.settle();
        let mut carrier = DelayedCarrier { page: &page, to_page: VecDeque::new(), seed: seed * 0x9e37_79b9 };
        let mut next = keys.iter();
        loop {
            // About one key to two carrier steps: the host is slower than the typist.
            if carrier.roll(3) == 0 {
                let Some(key) = next.next() else { break };
                carrier.press(key);
            } else {
                carrier.carry();
            }
        }
        carrier.drain();
        let shown: Vec<String> = (11..=14).map(|row| page.shown(page.at(row, 1))).collect();
        assert_eq!(shown, ["12345", "678", "hello", "24690"], "seed {seed}: {}", page.session.notice());
        assert_eq!(page.session.active(), Some(page.at(15, 1)), "seed {seed}");
        assert!(page.session.edit().is_none(), "seed {seed}");
    }
}

/// Native-only: holds a real workbook carrier's packets.
///
/// Govert, 2026-12-23: after F9 in manual calculation the status bar stayed on "Calculate" and "Worksheet window is
/// incomplete". The Windows program had sent the update of a finished calculation ahead of its cells.
#[test]
fn a_manual_calculation_shows_as_finished_when_its_cells_arrive_after_their_frame() {
    use calc_host::value::GridArea;
    use calc_skin::{Message, Provenance};

    let mut book = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    book.set_calculation_budget(calc_host::WorkBudget::evaluations(8));
    let sheet = Sheet::of(book.host().sheets()[0].id());
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let cell = |row, column| key(row, column).cell().unwrap();
    for intent in [
        SkinIntent::SetCalcMode(calc_host::CalcMode::Manual),
        SkinIntent::EnterCell { at: cell(1, 1), text: "1".into() },
        SkinIntent::EnterCell { at: cell(1, 2), text: "=$A$1*ROW()".into() },
        SkinIntent::Copy {
            from: GridArea::cell(cell(1, 2)),
            to: GridArea::new(cell(1, 2), cell(200, 2)).unwrap(),
            cut: false,
        },
    ] {
        assert!(book.dispatch(intent).accepted());
    }
    let page = Page::from_workbook(book);
    let status = page.session.following::<query::CalcState>();
    let cells = page.session.following::<query::Cells>();
    let window = || Some(query::Cells { interest: Interest::Area(calc_skin::grid::Area(key(65, 1), key(96, 4))) });
    let word = || match status.at(Some(query::CalcState)) {
        Live::Ready(answer) => answer.body.word(),
        _ => "none",
    };
    word();
    cells.at(window());
    page.settle();
    for round in 2..5 {
        page.host.with_session(SelectionCause::Open, |book| {
            assert!(book.dispatch(SkinIntent::EnterCell { at: cell(1, 1), text: round.to_string() }).accepted());
        });
        page.settle_page_only();
        assert_eq!(word(), "Calculate");
        page.session.command("calc.calculate").unwrap();
        page.settle_page_only();
        let mut words = std::collections::BTreeSet::new();
        while page.host.advance() {
            page.settle_page_only();
            words.insert(word());
        }
        assert_eq!(words, ["Calculating"].into(), "round {round}");
        // The last update's frame overtakes its cells.
        let (tiles, frames): (Vec<_>, Vec<_>) = page.port.next_packets().unwrap().into_iter()
            .partition(|packet| matches!(packet.envelope.message, Message::Tile(_)));
        assert!(!tiles.is_empty() && !frames.is_empty());
        for packet in frames.into_iter().chain(tiles) {
            page.session.deliver(packet);
        }
        page.settle_page_only();
        assert_eq!(word(), "", "round {round}");
        assert_eq!(page.session.notice(), "", "round {round}");
        let Live::Ready(shown) = cells.at(window()) else { panic!("no cells") };
        assert_eq!(shown.body.cells.len(), 32);
        for shown in &shown.body.cells {
            assert!(matches!(shown.shown.provenance, Provenance::Calculated { .. }), "{shown:?}");
            assert_eq!(shown.text, (round * shown.at.2).to_string());
        }
    }
}

/// Native-only: links the workbook service to exercise the shell's command table.
#[test]
fn run_macro_is_available_in_the_workbook_command_table() {
    let page = Page::open();
    let commands = page.session.search("Run macro");
    assert!(commands.iter().any(|spec| spec.id.0 == "macro.review"));
    assert!(page.session.command("macro.run").is_err());
}

/// Native-only: links the workbook service to exercise the shell's command table.
#[test]
fn dc_sei2d__go_to_finds_every_ribbon_command_by_its_caption_and_says_where_it_is() {
    let page = Page::open();
    let ribbon = dna_kit::ribbon::RibbonProfile::excel().resolve();
    let leaves = ribbon.leaves();
    let find = |text: &str| dna_kit::search::found(page.session, &leaves, text);
    let ready: Vec<String> = page.session.search("").iter().map(|spec| spec.id.to_string()).collect();
    let mut live = 0;
    for leaf in leaves.iter().filter(|leaf| ready.contains(&leaf.command)) {
        live += 1;
        let run = find(&leaf.label).into_iter().map(|found| found.run).find(|run| run.command.as_str() == leaf.command && run.args == leaf.args);
        assert!(run.is_some(), "{leaf:?}");
    }
    assert!(live > 600, "{live} of {}", leaves.len());
    // Its own caption is enough for Enter; the words of its tab narrow the list.
    let bold = find("bold");
    assert_eq!((bold[0].label.as_str(), bold[0].location.as_deref(), bold[0].keys.contains("Ctrl+B")), ("Bold", Some("Home > Font"), true));
    assert_eq!(dna_kit::search::exact(&bold, " Bold ").unwrap().command.as_str(), "grid.bold");
    let landscape = find("page landscape");
    assert_eq!(landscape[0].location.as_deref(), Some("Page Layout > Page Setup > Orientation"));
    // A command without a place on the ribbon is found too, and nothing is found for no words.
    assert!(find("open the selected").iter().all(|found| found.location.is_none()));
    assert!(find(" ").is_empty());
}

const MACRO_FIXTURE: &[u8] =
    include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

const GUARDED_PROBE: &str = r#"Public Sub Fill()
 Range("A1").Value2 = 42
End Sub
"#;

fn macro_file(source: &str) -> Vec<u8> {
    let bytes = vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", source),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", "Public Sub Workbook_Open()\n Range(\"A2\").Value2 = 89\nEnd Sub"),
    ]);
    vba_project::minimal_control(&bytes)
}

fn macro_page(source: &str) -> Page {
    let workbook = HostSession::open_named(
        Arc::new(MemorySource::new(macro_file(source))),
        &OpenPolicy::default(),
        HostOptions::default(),
        "Macro Review.xlsm",
    )
    .unwrap();
    Page::from_workbook(workbook)
}

fn macro_review(page: &Page) -> calc_skin::MacroReview {
    let result = Rc::new(RefCell::new(None));
    page.session.review_macro(Some("Module1.Fill".into()), {
        let result = result.clone();
        move |answer| *result.borrow_mut() = Some(answer)
    });
    page.settle();
    result.take().unwrap().unwrap()
}

fn macro_level(page: &Page, level: calc_skin::MacroSecurity) {
    page.session.set_macro_security(level, |result| { result.unwrap(); });
    page.settle();
}

fn run_macro(page: &Page, approval: u64) -> Result<calc_skin::MacroRun, calc_skin::Refusal> {
    let result = Rc::new(RefCell::new(None));
    page.session.run_macro(approval, {
        let result = result.clone();
        move |answer| *result.borrow_mut() = Some(answer)
    });
    page.settle();
    result.take().unwrap()
}

/// dc-15dk: the Macro security dialog has the open workbook's own level and the default for the others, warns before
/// Unguarded becomes either, and the status strip says the level. Native-only: compiles a real VBA file.
#[test]
fn macro_security_is_chosen_in_one_dialog_for_this_workbook_and_for_the_others() {
    use calc_macro_security::FileOrigin;
    use calc_skin::MacroSecurity::{Guarded, Off, Unguarded};
    use calc_skin_host::{MacroCarrier, WindowsCompatibility, WorkbookChoice, WorkbookChoices};
    use dna_kit::dialog::{self, Value};
    struct Kept;
    impl WorkbookChoices for Kept {
        fn windows_compatibility(&self) -> WindowsCompatibility {
            if cfg!(windows) { WindowsCompatibility::NoChoice } else { WindowsCompatibility::PerWorkbook }
        }
        fn read(&self, _: &str) -> WorkbookChoice {
            WorkbookChoice::default()
        }
        fn keep(&self, _: &str, _: &WorkbookChoice) -> Result<(), String> {
            Ok(())
        }
    }
    let started = |origin| {
        let page = Page::open();
        page.host.remember_choices(Rc::new(Kept), None);
        page.host.start_file_macros(MacroCarrier::Desktop, Default::default(), FileOrigin::Local).unwrap();
        page.host.stage_desktop_file("Macros.xlsm".into(), "/books/Macros.xlsm".into(), macro_file(GUARDED_PROBE), origin);
        page.session.open("Macros.xlsm".into(), macro_file(GUARDED_PROBE));
        page.settle();
        page
    };
    let open = |page: &Page| {
        page.session.command("macro.security").unwrap();
        page.settle();
        dialog::poll(page.session);
        assert!(dialog::is_ready(page.session), "{}", dialog::probe(page.session));
    };
    let shown = |page: &Page, id| (dna_kit::dialogs::macro_security::FAMILY.shown)(&dialog::state(page.session).unwrap(), id);
    let choose = |page: &Page, id, value: &str| dialog::change(page.session, id, Value::Choice(Some(value.into())));
    let accept = |page: &Page| {
        dialog::accept(page.session).unwrap();
        page.settle();
        assert_eq!(page.session.last_refusal(), None);
    };
    let file = |page: &Page| page.session.summary().unwrap().file_macros.unwrap();
    let (level, default) = ("macro-security.level", "macro-security.default");

    let page = started(FileOrigin::Local);
    assert_eq!((file(&page).policy.level(), file(&page).enabled), (Off, false));
    open(&page);
    let choice = |page: &Page, id: &str| dialog::read(page.session, |state| state.choice(id).map(str::to_owned)).unwrap();
    assert_eq!((choice(&page, level).as_deref(), choice(&page, default).as_deref()), (Some("default"), Some("off")));
    let offered = cfg!(not(windows));
    assert_eq!(shown(&page, "macro-security.windows"), offered);
    assert!(!shown(&page, "macro-security.warning"));
    // Its own level and Windows compatibility in one go; the default stays.
    choose(&page, level, "guarded");
    if offered {
        dialog::change(page.session, "macro-security.windows", Value::Flag(Some(true)));
    }
    accept(&page);
    let now = file(&page);
    assert_eq!((now.policy.own(), now.policy.default_level(), now.enabled, now.windows_compatibility), (Some(Guarded), Off, true, offered.then_some(true)));
    // The default alone, with its warning as soon as it is chosen.
    open(&page);
    assert_eq!(choice(&page, level).as_deref(), Some("guarded"));
    choose(&page, default, "unguarded");
    assert!(shown(&page, "macro-security.warning"));
    accept(&page);
    assert_eq!((file(&page).policy.own(), file(&page).policy.default_level()), (Some(Guarded), Unguarded));
    // Back to the default while that goes to Off: Unguarded never holds on the way.
    open(&page);
    assert!(shown(&page, "macro-security.warning"));
    choose(&page, level, "default");
    choose(&page, default, "off");
    accept(&page);
    assert_eq!((file(&page).policy.own(), file(&page).policy.level(), file(&page).enabled), (None, Off, false));

    // A file from the internet: the dialog says so beside Unguarded, and OK is then the confirmation the program asks for.
    let page = started(FileOrigin::Zone(3));
    assert!(file(&page).blocked.is_some());
    open(&page);
    assert!(!shown(&page, "macro-security.outside"));
    choose(&page, level, "unguarded");
    assert!(shown(&page, "macro-security.outside"));
    accept(&page);
    assert_eq!((file(&page).policy.level(), file(&page).enabled), (Unguarded, true));
}

/// Native-only: the workbook service reads the macros of an authored file.
#[test]
fn alt_f8_lists_the_macros_a_person_can_run_and_takes_a_name_without_its_module() {
    let page = macro_page(concat!(
        "Sub Fill()\nEnd Sub\nPublic Static Sub Report ( )\nEnd Sub\nsub bare\nEnd Sub\nSub Long_ _\n()\nEnd Sub\n",
        "Private Sub Hidden()\nEnd Sub\nSub Takes(x)\nEnd Sub\nFunction Area()\nEnd Function\n'Sub Remark()\n",
    ));
    assert!(page.press("Alt+F8", Focus::Stage));
    let review = macro_review(&page);
    assert_eq!(review.macros, ["Module1.bare", "Module1.Fill", "Module1.Long_", "Module1.Report", "ThisWorkbook.Workbook_Open"]);
    let named = Rc::new(RefCell::new(None));
    page.session.review_macro(Some("report".into()), {
        let named = named.clone();
        move |answer| *named.borrow_mut() = Some(answer)
    });
    page.settle();
    assert_eq!(named.take().unwrap().unwrap().procedure.as_deref(), Some("Module1.Report"));
}

/// Native-only: drives the workbook VBA command over the shell's normal packet carrier.
#[test]
fn macro_review_is_read_only_and_guarded_approval_is_single_use() {
    use calc_skin::{MacroSecurity, Refusal};
    let page = macro_page(GUARDED_PROBE);
    let off = macro_review(&page);
    assert_eq!(off.mode, MacroSecurity::Off);
    assert!(off.module_source.unwrap().contains("Range(\"A1\")"));
    assert!(off.blocked.is_some());
    assert!(off.approval.is_none());
    assert_eq!(run_macro(&page, 1), Err(Refusal::PolicyRefused));
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(2, 1)), "");

    macro_level(&page, MacroSecurity::Guarded);
    let stale = macro_review(&page).approval.unwrap();
    macro_level(&page, MacroSecurity::Off);
    macro_level(&page, MacroSecurity::Guarded);
    assert!(matches!(run_macro(&page, stale), Err(Refusal::Invalid { .. })));
    let review = macro_review(&page);
    assert_eq!(review.mode, MacroSecurity::Guarded);
    assert!(!review.reach.is_empty());
    assert!(review.grants.is_empty());
    assert_eq!(page.shown(page.at(1, 1)), "");
    let approval = review.approval.unwrap();
    let run = run_macro(&page, approval).unwrap();
    assert_eq!(run.error, None);
    assert!(run.denials.is_empty());
    assert_eq!(run_macro(&page, approval), Err(Refusal::PolicyRefused));
    assert_eq!(page.shown(page.at(1, 1)), "42");
    assert_eq!(page.shown(page.at(2, 1)), "");
}

/// Native-only: checks CalcVBA's observed denial through the workbook carrier.
#[test]
fn macro_run_reports_a_denial_handled_by_vba() {
    let page = macro_page(
        "Public Sub Fill()\n On Error Resume Next\n Dim value As String\n \
         value = Environ(\"DNACALC_SYNTHETIC_SETTING\")\n Range(\"A1\").Value2 = Err.Number\nEnd Sub",
    );
    macro_level(&page, calc_skin::MacroSecurity::Guarded);
    let run = run_macro(&page, macro_review(&page).approval.unwrap()).unwrap();
    assert!(run.error.is_none());
    assert_eq!(run.denials.len(), 1);
    assert_eq!(page.shown(page.at(1, 1)), "70");
}

/// Native-only: runs VBA through the workbook carrier.
/// dc-63dlo: the desktop's message says what kind of failure it was. An error VBA raised is never
/// called a missing part of DNA Calc, and a failed outside object says who decided.
#[test]
fn a_failed_macro_names_the_real_cause() {
    use calc_skin::{MacroSecurity, Refusal};
    let run = |level: MacroSecurity, body: &str| {
        let page = macro_page(&format!("Public Sub Fill()\n Dim o As Object\n {body}\nEnd Sub\n"));
        macro_level(&page, level);
        run_macro(&page, macro_review(&page).approval.unwrap()).unwrap()
    };
    let create = "Set o = CreateObject(\"No.Such.Class\")";

    let own = run(MacroSecurity::Guarded, "Err.Raise 1000, , \"Mine\"");
    assert_eq!(own.error, Some(Refusal::Excel { reason: "VBA error 1000 · Mine".into() }));
    assert_eq!(own.explanation, None);

    let refused = run(MacroSecurity::Guarded, "ActiveWindow.Split = True");
    assert!(matches!(&refused.error, Some(Refusal::NotModelled { owner, .. }) if owner.starts_with("dc-")), "{refused:?}");
    assert_eq!(refused.explanation, None);

    let denied = run(MacroSecurity::Guarded, create);
    assert!(matches!(&denied.error, Some(Refusal::Excel { reason }) if reason.contains("429")), "{denied:?}");
    let why = denied.explanation.expect("the record");
    assert!(why.starts_with("Module1 line 3: create No.Such.Class (late bound)"), "{why}");
    assert!(why.contains("decided by the policy"), "{why}");

    let caught = run(MacroSecurity::Guarded, &format!("On Error Resume Next\n {create}"));
    assert_eq!(caught.error, None);
    assert!(caught.explanation.is_some_and(|why| why.starts_with("Module1 line 4: ")));
}

/// Native-only: checks the host's workbook checkpoint through the macro and history carrier.
#[test]
fn a_faulted_macro_has_one_checkpoint_for_its_writes_and_application_settings() {
    use calc_skin::{MacroSecurity, Operation, Refusal, Reversibility, WorkbookPort};

    let page = macro_page(r#"Public Sub Fill()
 Static runs As Long
 runs = runs + 1
 Range("A1").Value2 = runs
 Range("B1").Value2 = runs * 10
 Application.Calculation = -4135
 Application.EnableEvents = False
 Err.Raise 2705, "Checkpoint probe", "Intentional fault"
End Sub
"#);
    let state = || page.host.with_session(SelectionCause::History, |workbook| {
        (workbook.history_depth(), workbook.calc_mode(), workbook.workbook_events_enabled())
    });
    let initial = state();
    macro_level(&page, MacroSecurity::Guarded);
    let fault = run_macro(&page, macro_review(&page).approval.unwrap()).unwrap();
    assert!(matches!(fault.error, Some(Refusal::Excel { reason }) if reason.contains("2705")));
    assert_eq!(page.shown(page.at(1, 1)), "1");
    assert_eq!(page.shown(page.at(1, 2)), "10");
    assert_eq!(state(), ((1, 0), calc_doc::CalcMode::Manual, false));

    let history = page.host.with_session(SelectionCause::History, |workbook| workbook.skin_history());
    assert_eq!(history.0.len(), 1);
    let entry = &history.0[0];
    assert_eq!(entry.cells_touched, 2);
    assert!(matches!(&entry.origin, Origin::Macro { procedure, .. } if procedure == "Module1.Fill"));
    assert!(matches!(entry.reversibility, Reversibility::Irreversible { .. }));
    assert!(matches!(page.port.run(Operation::Undo), Err(Refusal::Irreversible { .. })));

    let start = std::time::Instant::now();
    page.port.run(Operation::RestoreCheckpoint { workbook: entry.at.workbook, entry: entry.id }).unwrap();
    page.settle();
    println!("checkpoint restore and publication took {:?}", start.elapsed());
    assert_eq!(state(), initial);
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(1, 2)), "");

    let fault = run_macro(&page, macro_review(&page).approval.unwrap()).unwrap();
    assert!(fault.error.is_some());
    assert_eq!(page.shown(page.at(1, 1)), "2");
    assert_eq!(page.shown(page.at(1, 2)), "20");
}

/// Native-only: runs the VBA view verbs through the workbook carrier into the installed shell.
#[test]
fn macro_view_requests_wait_for_the_cell_draft_and_leave_workbook_history_alone() {
    let page = macro_page(r#"Public Sub Fill()
 Application.Run "DnaCalc.View.ShowPanel", "inspector.trace", True
 Application.Run "DnaCalc.View.Switch", "notebook"
End Sub
"#);
    macro_level(&page, calc_skin::MacroSecurity::Guarded);
    let approval = macro_review(&page).approval.unwrap();
    let before = page.session.stamp().unwrap();
    assert!(page.press("x", Focus::Stage));
    assert_eq!(page.session.edit().unwrap().text, "x");

    let run = run_macro(&page, approval).unwrap();
    assert_eq!(run.error, None);
    assert_eq!(page.session.view().0, "classic");
    assert_eq!(page.session.edit().unwrap().text, "x");
    let trace = page.registry.docks().filter_map(|dock| dock.panel)
        .find(|panel| panel.id == "inspector.trace").unwrap();
    assert!(!(trace.visible)(page.session));

    page.session.cancel();
    page.settle();
    assert_eq!(page.session.view().0, "notebook");
    assert!((trace.visible)(page.session));
    assert!(page.press("Alt+ArrowLeft", Focus::Stage));
    assert_eq!(page.session.view().0, "classic");
    assert!(page.press("Alt+ArrowLeft", Focus::Stage));
    assert!(!(trace.visible)(page.session));
    assert_eq!(page.session.stamp(), Some(before));
    assert_eq!(page.host.with_session(SelectionCause::History, |book| book.history_depth()), (0, 0));
}

/// Native-only: verifies the aliases keep the range that VBA selected after requesting a view.
#[test]
fn macro_view_switch_on_the_selected_sheet_preserves_the_vba_range() {
    let page = macro_page(r#"Public Sub Fill()
 Application.Run "DnaCalc.View", "Notebook", "Cases"
 Application.Run "DnaCalc.Select", "Cases!B2:C3"
 Application.Run "DnaCalc.Panel", "inspector.trace", True
 Application.Run "DnaCalc.Panel", "inspector.trace", False
End Sub
"#);
    macro_level(&page, calc_skin::MacroSecurity::Guarded);
    let run = run_macro(&page, macro_review(&page).approval.unwrap()).unwrap();
    assert_eq!(run.error, None);
    assert_eq!(page.session.view().0, "notebook");
    assert_eq!(page.session.active(), Some(page.at(2, 2)));
    let selection = page.session.selection().unwrap();
    assert!(matches!(selection.target, calc_skin::SourceRef::Cells { areas, .. }
        if areas == [calc_skin::grid::Area(page.at(2, 2), page.at(3, 3))]));
    let trace = page.registry.docks().filter_map(|dock| dock.panel)
        .find(|panel| panel.id == "inspector.trace").unwrap();
    assert!(!(trace.visible)(page.session));
    assert!(page.press("Alt+ArrowLeft", Focus::Stage));
    assert!((trace.visible)(page.session));
}

/// Native-only: links calc-host and calc-engine, which the page packages do not build for the browser tests.
#[test]
fn a_person_moves_types_commits_and_undoes_through_commands() {
    let page = Page::open();
    let session = page.session;
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert!(session.summary().is_some());

    // Grid motion is Classic's command, reached through the keymap.
    assert!(page.press("ArrowDown", Focus::Stage));
    assert!(page.press("ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));

    // A printable key on the stage starts the one draft; Enter in the editor sends it through
    // the seam.
    assert!(page.press("=", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Enter);
    assert!(
        !page.press("2", Focus::Editor),
        "the editor types its own text"
    );
    session.edit_text("=21*2".into());
    assert_eq!(session.entry(), "=21*2");
    assert!(
        page.press("ArrowDown", Focus::Editor) == false,
        "motion waits while a draft is open"
    );
    assert!(page.press("Enter", Focus::Editor));
    assert_eq!(session.mode(), InputMode::Ready);
    assert_eq!(session.seam(), Seam::Idle);
    assert_eq!(session.notice(), "");
    assert_eq!(page.shown(page.at(2, 2)), "42");
    assert_eq!(session.active(), Some(page.at(3, 2)));
    assert!(page.press("ArrowUp", Focus::Stage));
    assert_eq!(session.entry(), "=21*2");

    // F2 opens the entry the host reports.
    assert!(page.press("F2", Focus::Stage));
    let draft = session.edit().expect("F2 opens a draft");
    assert_eq!(
        (draft.text.as_str(), draft.mode),
        ("=21*2", InputMode::Edit)
    );
    assert!(page.press("Escape", Focus::Editor));
    assert_eq!(session.edit(), None);

    // The one history.
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert!(
        session.notice().starts_with("Undid · "),
        "{}",
        session.notice()
    );
    assert_eq!(session.entry(), "");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "42");
}

/// Native-only: uses the real shell command table, session and workbook host (dc-z3zg5).
#[test]
fn steps_are_kept_only_when_asked_for_and_hold_nothing_of_the_workbook() {
    use dna_kit::steps;
    let page = Page::open();
    let session = page.session;
    let enter = |text: &str| {
        session.begin_edit(session.active().unwrap(), Some(text.into()));
        assert!(page.press("Enter", Focus::Editor));
        page.settle();
    };
    enter("before");
    assert!(!steps::on(session) && steps::lines(session).is_empty());
    steps::keep(session, true);
    assert!(steps::lines(session).is_empty(), "nothing from before is there");
    enter("Anna's salary");
    enter("=\"secret\"&1");
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    let lines = steps::lines(session);
    assert_eq!(lines, ["Entered a value", "Entered a formula", "Undo"]);
    steps::clear(session);
    assert!(steps::on(session) && steps::lines(session).is_empty());
    enter("x");
    steps::keep(session, false);
    assert!(!steps::on(session) && steps::lines(session).is_empty());
    assert_eq!(session.view_in_words(), "Grid");
}

/// Native-only: checks the shell's key routing for worksheet and formula-bar focus.
#[test]
fn classic_scroll_shortcut_leaves_control_backspace_to_the_formula_bar() {
    let page = Page::open();
    let session = page.session;
    let selection = session.selection();
    assert_eq!(session.mode(), dna_kit::InputMode::Ready);
    assert!(!page.press("Backspace", Focus::Editor));
    assert!(!page.press("Delete", Focus::Editor));
    assert!(!page.press("Ctrl+Backspace", Focus::Editor));
    assert!(page.press("Ctrl+Backspace", Focus::Stage));
    assert_eq!(session.selection(), selection);
}

/// Native-only: links calc-host and calc-engine, which the page packages do not build for the browser tests.
#[test]
fn keys_in_another_field_stay_that_fields() {
    let page = Page::open();
    let session = page.session;
    // Enter in the Name Box is the Name Box's, typing is typing, and Alt+Q still opens search.
    assert!(!page.press("Enter", Focus::Field));
    assert!(!page.press("x", Focus::Field));
    assert_eq!(
        (session.active(), session.edit()),
        (Some(page.at(1, 1)), None)
    );
    assert!(page.press("Alt+q", Focus::Field));
}

/// Native-only: uses the real shell command table, session and workbook host.
#[test]
fn classic_deck_folding_keeps_the_active_cell_and_workbook_revision() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 2));
    page.settle();
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+F1", Focus::Stage));
    assert!(page.press("Ctrl+F1", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: drives the Help chord through the workbook shell and Session.
#[test]
fn classic_help_keeps_the_active_cell_and_workbook_revision() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 2));
    page.settle();
    let before = session.stamp().unwrap().model;
    assert!(page.press("F1", Focus::Stage));
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: runs the confirmed selection and worksheet view through CalcHost and saves a scratch XLSX.
#[test]
fn classic_freeze_panes_key_tip_persists_and_toggles() {
    let page = Page::open();
    let session = page.session;
    let active = page.at(4, 3);
    session.select_cell(active);
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    page.settle();

    for key in ["F10", "w", "f", "f"] {
        assert!(page.press(key, Focus::Stage));
    }
    assert!(
        matches!(session.read(geometry), Live::Ready(answer)
            if (answer.body.frozen_rows, answer.body.frozen_columns) == (3, 2)),
        "the key path must freeze the rows above C4 and columns to its left"
    );
    assert_eq!(session.active(), Some(active));

    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Frozen.xlsx".into(), bytes);
    page.settle();
    let Key(sheet, generation, _, _) = session.active().unwrap();
    let geometry = session.watch(query::Geometry { sheet: Sheet(sheet, generation) });
    page.settle();
    assert!(matches!(session.read(geometry), Live::Ready(answer)
        if (answer.body.frozen_rows, answer.body.frozen_columns) == (3, 2)));

    for key in ["F10", "w", "f", "f"] {
        assert!(page.press(key, Focus::Stage));
    }
    assert!(matches!(session.read(geometry), Live::Ready(answer)
        if (answer.body.frozen_rows, answer.body.frozen_columns) == (0, 0)));
}

/// Native-only: routes the two named freeze gestures through the shell and workbook service.
#[test]
fn classic_freeze_top_row_and_first_column_pin_one_band() {
    let page = Page::open();
    let session = page.session;
    let active = page.at(4, 3);
    session.select_cell(active);
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    page.settle();
    let freeze = |leaf| {
        for key in ["F10", "w", "f", leaf] {
            assert!(page.press(key, Focus::Stage), "{key}");
        }
        assert_eq!(session.active(), Some(active));
        match session.read(geometry) {
            Live::Ready(answer) => (answer.body.frozen_rows, answer.body.frozen_columns),
            _ => panic!("the worksheet geometry is unavailable"),
        }
    };
    assert_eq!(freeze("r"), (1, 0));
    assert_eq!(freeze("f"), (0, 0));
    assert_eq!(freeze("c"), (0, 1));
}

/// Native-only: drives the Classic command through CalcHost and round-trips a scratch XLSX.
#[test]
fn classic_gridlines_key_tip_persists_as_a_worksheet_view() {
    let page = Page::open();
    let session = page.session;
    page.settle();
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    page.settle();
    let before = session.stamp().unwrap();
    for key in ["F10", "w", "v", "g"] {
        assert!(page.press(key, Focus::Stage));
    }
    let after = session.stamp().unwrap();
    let show = page.host.with_session(SelectionCause::Open, |book| {
        book.host().sheet_view(page.sheet.id()).unwrap().show_grid_lines.unwrap_or(true)
    });
    assert!(!show, "the Classic command turned off the active sheet's gridlines");
    assert_eq!((after.model, after.calc), (before.model, before.calc));
    assert_ne!(after.view, before.view);
    assert!(session.summary().unwrap().layout_edited);
    assert!(matches!(session.read(geometry), Live::Ready(answer) if answer.stamp.view == after.view));

    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Gridlines.xlsx".into(), bytes);
    page.settle();
    let opened_sheet = session.active().unwrap();
    let opened_sheet = Sheet(opened_sheet.0, opened_sheet.1);
    assert_eq!(
        page.host.with_session(SelectionCause::Open, |book| {
            book.host().sheet_view(opened_sheet.id()).unwrap().show_grid_lines
        }),
        Some(false)
    );
}

/// Native-only: drives the Classic view key tips through CalcHost and round-trips a scratch XLSX.
#[test]
fn classic_sheet_view_key_tips_persist_the_view_mode() {
    let page = Page::open();
    let session = page.session;
    page.settle();
    let mode = |page: &Page, sheet: Sheet| {
        page.host.with_session(SelectionCause::Open, |book| book.host().sheet_view(sheet.id()).unwrap().mode)
    };
    for (keys, expected) in [
        (["F10", "w", "p"], calc_host::SheetViewMode::PageLayout),
        (["F10", "w", "i"], calc_host::SheetViewMode::PageBreakPreview),
    ] {
        for key in keys {
            assert!(page.press(key, Focus::Stage));
        }
        page.settle();
        assert_eq!(mode(&page, page.sheet), Some(expected));
    }
    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("View.xlsx".into(), bytes);
    page.settle();
    let opened = session.active().unwrap();
    let opened = Sheet(opened.0, opened.1);
    assert_eq!(mode(&page, opened), Some(calc_host::SheetViewMode::PageBreakPreview));
    for key in ["F10", "w", "l"] {
        assert!(page.press(key, Focus::Stage));
    }
    page.settle();
    assert_eq!(mode(&page, opened), Some(calc_host::SheetViewMode::Normal));
}

/// Native-only: drives the Classic zoom command through CalcHost and round-trips an authored XLSX.
#[test]
fn classic_worksheet_zoom_steps_save_and_reopen_without_a_model_edit() {
    let page = Page::open();
    let session = page.session;
    let at = page.at(2, 2);
    session.select_cell(at);
    page.settle();
    let before = session.stamp().unwrap();
    let zoom = |session: Session| match session.worksheet_geometry() {
        Live::Ready(answer) => answer.body.zoom,
        other => panic!("worksheet geometry was unavailable: {other:?}"),
    };
    assert_eq!(zoom(session), 100);
    for (command, expected) in [
        ("grid.zoom-in", 125),
        ("grid.zoom-out", 100),
        ("grid.zoom-out", 80),
    ] {
        let previous = session.stamp().unwrap();
        session.command(command).unwrap();
        page.settle();
        let after = session.stamp().unwrap();
        assert_eq!(zoom(session), expected);
        assert_eq!(session.active(), Some(at));
        assert_eq!((after.model, after.calc), (before.model, before.calc));
        assert!(after.view > previous.view);
    }
    assert!(session.summary().unwrap().layout_edited);

    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Zoom.xlsx".into(), bytes);
    page.settle();
    assert_eq!(zoom(session), 80);
    assert_eq!(session.stamp().unwrap().model.0, 0);

    for (command, limit) in [("grid.zoom-in", 400), ("grid.zoom-out", 10)] {
        for _ in 0..20 {
            session.command(command).unwrap();
            page.settle();
        }
        assert_eq!(zoom(session), limit);
        let at_limit = session.stamp().unwrap();
        session.command(command).unwrap();
        page.settle();
        assert_eq!(session.stamp(), Some(at_limit));
    }
}

/// Native-only: drives both Show Formulas shortcuts through the workbook service.
#[test]
fn classic_show_formulas_is_a_worksheet_view_change() {
    let page = Page::open();
    let session = page.session;
    let at = page.at(2, 2);
    session.select_cell(at);
    page.settle();
    session.begin_edit(at, Some("=1+2".into()));
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(at), "3");
    let before = session.stamp().unwrap();

    assert!(page.press("Ctrl+`", Focus::Stage));
    let after = session.stamp().unwrap();
    assert_eq!(after.model, before.model);
    assert_eq!(after.view.0, before.view.0 + 1);
    assert_eq!(session.active(), Some(at));
    assert_eq!(page.shown(at), "3");
    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        assert_eq!(book.host().sheet_view(page.sheet.id()).unwrap().show_formulas, Some(true));
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });

    for key in ["F10", "m", "h"] {
        assert!(page.press(key, Focus::Stage));
    }
    let back = session.stamp().unwrap();
    assert_eq!(back.model, before.model);
    assert_eq!(back.view.0, before.view.0 + 2);
    assert_eq!(session.active(), Some(at));
    assert_eq!(page.host.with_session(SelectionCause::Open, |book| {
        book.host().sheet_view(page.sheet.id()).unwrap().show_formulas
    }), Some(false));

    session.open("Show Formulas.xlsx".into(), bytes);
    page.settle();
    let active = session.active().unwrap();
    let sheet = Sheet(active.0, active.1);
    assert_eq!(page.host.with_session(SelectionCause::Open, |book| {
        book.host().sheet_view(sheet.id()).unwrap().show_formulas
    }), Some(true));
}

fn save_protected(book: &mut HostSession, sheet: calc_host::value::SheetId) -> Vec<u8> {
    save_protected_allowing(book, sheet, [false; 11])
}

/// `allow` is in `Worksheet.Protect` argument order: the first is AllowFormattingCells.
fn save_protected_allowing(book: &mut HostSession, sheet: calc_host::value::SheetId, allow: [bool; 11]) -> Vec<u8> {
    let policy = calc_doc::SavePolicy {
        views: Some(Arc::new(calc_doc::SaveViews {
            revision: book.host().model().revision().get(),
            active_sheet: Some(sheet),
            sheets: Default::default(),
            display_objects: None,
            edit_ranges: Default::default(),
            protections: [(
                sheet,
                Some(calc_doc::SheetProtectionSave {
                    contents: true,
                    file: calc_doc::FileProtection { allow, ..Default::default() },
                }),
            )].into(),
            book_protection: None,
        })),
        ..Default::default()
    };
    let mut bytes = Vec::new();
    book.save(&policy, &mut bytes).unwrap();
    bytes
}

/// Native-only: opens a protected scratch workbook and reads the Classic cell projection.
#[test]
fn classic_show_formulas_respects_hidden_styles_on_protected_sheets() {
    use calc_skin::{WorkbookPort, grid::Area, query::Query};

    let page = Page::open();
    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let at = calc_host::value::CellKey::new(page.sheet.id(), 2, 2).unwrap();
        let visible = calc_host::value::CellKey::new(page.sheet.id(), 2, 3).unwrap();
        let mut styles = book.host().styles().as_ref().clone();
        let mut hidden = styles.cell_formats[0].clone();
        hidden.apply_protection = true;
        hidden.protection.get_or_insert_with(Default::default).hidden = Some(true);
        let style = styles.cell_formats.len() as u32;
        styles.cell_formats.push(hidden);
        let input = calc_host::interpret_entry("=1+2").unwrap().unwrap();
        let receipt = book.dispatch(SkinIntent::Edit {
            edits: vec![
                calc_host::CellEdit::Styles(Arc::new(styles)),
                calc_host::CellEdit::Set { at, input: input.clone() },
                calc_host::CellEdit::Set { at: visible, input },
                calc_host::CellEdit::SetFormat { at, format: Some(style) },
            ],
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
        save_protected(book, at.sheet())
    });
    page.session.open("Hidden Formula.xlsx".into(), bytes);
    page.settle();
    assert!(page.press("Ctrl+`", Focus::Stage));
    let at = page.session.active().unwrap();
    let (hidden, visible) = (Key(at.0, at.1, 2, 2), Key(at.0, at.1, 2, 3));
    let request = query::Cells { interest: Interest::Area(Area(hidden, visible)) };
    let answer = page.port.ask(request.request(), page::BUDGET).unwrap();
    let window = query::Cells::decode(answer).unwrap().body;
    let cell = |at| window.cells.iter().find(|cell| cell.at == at).unwrap();
    assert_eq!(cell(hidden).text, "3");
    assert!(!cell(hidden).showable_formula);
    assert!(cell(visible).showable_formula);
}

/// Native-only: drives AutoFilter through the real Classic command and workbook session.
#[test]
fn classic_filter_key_tip_uses_the_current_region_and_undoes_the_toggle() {
    let page = Page::open();
    let session = page.session;
    for (row, column, text) in [
        (1, 1, "Region"),
        (1, 2, "Units"),
        (2, 1, "North"),
        (2, 2, "2"),
        (3, 1, "East"),
        (3, 2, "3"),
        (1, 4, "Outside"),
    ] {
        session.begin_edit(page.at(row, column), Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    session.select_cell(page.at(2, 2));
    page.settle();
    let filter_range = || page.host.with_session(SelectionCause::Open, |book| {
        book.host().model().definitions().auto_filter(page.sheet.id())
            .map(|filter| calc_skin::grid::Area::of(filter.area))
    });
    let range = calc_skin::grid::Area(page.at(1, 1), page.at(3, 2));
    assert_eq!(filter_range(), None);
    for key in ["F10", "a", "t"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(filter_range(), Some(range), "{} · {:?}", session.notice(), session.seam());
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert_eq!(page.shown(page.at(2, 2)), "2");
    assert!(page.press("Ctrl+Shift+l", Focus::Stage));
    assert_eq!(filter_range(), None);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(filter_range(), Some(range));
}

/// Native-only: drives CalcHost's fill planner through Classic keyboard commands.
#[test]
fn classic_fill_down_and_right_translate_formulas_as_separate_undo_steps() {
    let page = Page::open();
    let session = page.session;
    for (row, column, text) in [(1, 1, "10"), (2, 1, "30"), (1, 2, "=A1+1"), (4, 1, "4"), (4, 2, "=A4")] {
        session.begin_edit(page.at(row, column), Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    session.select_cell(page.at(1, 2));
    page.settle();
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert!(page.press("Ctrl+d", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "31");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(1, 2)), "11");

    session.select_cell(page.at(4, 2));
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Ctrl+r", Focus::Stage));
    assert_eq!(page.shown(page.at(4, 3)), "4");
    session.select_cell(page.at(4, 3));
    page.settle();
    assert_eq!(session.entry(), "=B4");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(4, 3)), "");
}

/// Native-only: drives the single-cell Fill Right shortcut and Deck action through the workbook service.
#[test]
fn classic_fill_right_on_one_cell_uses_the_cell_to_its_left() {
    let page = Page::open();
    let session = page.session;
    for (column, text) in [(1, "5"), (2, "99")] {
        session.begin_edit(page.at(1, column), Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    let target = page.at(1, 2);
    session.select_cell(target);
    page.settle();
    assert!(page.press("Ctrl+r", Focus::Stage));
    assert_eq!(page.shown(target), "5");
    assert_eq!(session.active(), Some(target));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(target), "99");

    for key in ["F10", "h", "f", "i", "r"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(page.shown(target), "5");
    assert_eq!(page.shown(page.at(1, 1)), "5");
    assert_eq!(session.active(), Some(target));
}

/// Native-only: drives the Classic key-tip commands through the real workbook service.
#[test]
fn classic_fill_menu_copies_from_the_bottom_and_right_edges() {
    let page = Page::open();
    let session = page.session;
    for (row, column, text) in [
        (2, 1, "5"),
        (3, 1, "7"),
        (3, 2, "=A3*2"),
        (1, 3, "7"),
        (1, 4, "4"),
        (2, 4, "=D1+1"),
    ] {
        session.begin_edit(page.at(row, column), Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    let fill_menu = || {
        for key in ["F10", "h", "f", "i"] {
            assert!(page.press(key, Focus::Stage));
        }
        assert_eq!(session.key_tip_path().as_deref(), Some("H F I"));
    };

    session.select_cell(page.at(1, 2));
    page.settle();
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    fill_menu();
    assert!(page.press("u", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "10");
    assert_eq!(page.shown(page.at(3, 2)), "14");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");

    session.select_cell(page.at(2, 2));
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    fill_menu();
    assert!(page.press("l", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "1");
    assert_eq!(page.shown(page.at(2, 3)), "8");
    assert_eq!(page.shown(page.at(2, 4)), "5");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(2, 3)), "");
}

/// Native-only: drives the Classic name manager through the real workbook service.
#[test]
fn classic_name_manager_versions_and_undoes_defined_names() {
    use calc_skin::{InventoryItem, InventoryKind, NameChange, NameScope};
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 2));
    page.settle();
    let before = session.stamp().unwrap();
    assert!(page.press("Ctrl+F3", Focus::Stage));
    assert_eq!(session.stamp(), Some(before));
    let names = session.watch(query::Inventory { kinds: vec![InventoryKind::Names] });
    page.settle();
    let change = |base, change| {
        session.run(&dna_kit::Invocation {
            command: CommandId::new("classic.change-name"),
            args: serde_json::json!((base, NameScope::Workbook, change)),
        }).unwrap();
        page.settle();
    };
    let formula = |wanted: &str| {
        let Live::Ready(answer) = session.read(names) else {
            panic!("the name inventory did not arrive");
        };
        answer.body.into_iter().find_map(|item| match item {
            InventoryItem::Name { scope: NameScope::Workbook, name, formula, hidden: false, .. }
                if name == wanted => Some(formula),
            _ => None,
        })
    };
    change(before.model, NameChange::Define { name: "Rate".into(), formula: "=5".into(), comment: None });
    assert_eq!(formula("Rate").as_deref(), Some("=5"));
    let created = session.stamp().unwrap().model;
    let update = NameChange::SetFormula { name: "Rate".into(), formula: "=7".into(), comment: None };
    change(before.model, update.clone());
    assert_eq!(session.stamp().unwrap().model, created);
    assert_eq!(formula("Rate").as_deref(), Some("=5"));
    assert_eq!(formula("TaxRate"), None);

    change(created, update);
    assert_eq!(formula("Rate").as_deref(), Some("=7"));
    change(session.stamp().unwrap().model, NameChange::Rename { name: "Rate".into(), to: "TaxRate".into() });
    assert_eq!(formula("TaxRate").as_deref(), Some("=7"));
    assert_eq!(formula("Rate"), None);
    change(session.stamp().unwrap().model, NameChange::Remove { name: "TaxRate".into() });
    assert_eq!(formula("TaxRate"), None);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(formula("TaxRate").as_deref(), Some("=7"));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert!(page.press("Escape", Focus::ActionField));
}

/// Native-only: follows Classic's auditing commands through the workbook shell.
#[test]
fn classic_trace_keys_do_not_edit_the_sheet_or_move_its_selection() {
    let page = Page::open();
    let session = page.session;
    session.begin_edit(page.at(2, 2), Some("=A1*2".into()));
    session.commit_edit();
    page.settle();
    let stamp = session.stamp().unwrap();
    for key in ["F10", "m", "p"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(session.last_refusal().is_none(), "{}", session.notice());
    assert_eq!(session.active(), Some(page.at(2, 2)));
    for key in ["F10", "m", "a", "a"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(session.last_refusal().is_none(), "{}", session.notice());
    assert_eq!(session.stamp().unwrap().model, stamp.model);
}

/// Native-only: tests selection and editor focus through the real workbook page commands.
#[test]
fn the_formula_editor_keeps_native_clipboard_chords_before_a_draft_starts() {
    let page = Page::open();
    let session = page.session;
    assert_eq!(session.mode(), InputMode::Ready);
    assert!(!page.press("Ctrl+a", Focus::Editor));
    assert!(!page.press("Ctrl+c", Focus::Editor));
    assert!(!page.press("Ctrl+Shift+v", Focus::Editor));
    assert!(session.notice().is_empty());
    assert!(page.press("Ctrl+c", Focus::Stage));
    assert!(session.notice().contains("Copied worksheet cells"));
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn classic_key_tips_keep_the_excel_path_and_return_to_the_grid() {
    let page = Page::open();
    let session = page.session;
    let model = session.stamp().unwrap().model;
    assert!(page.press("F10", Focus::Stage));
    assert_eq!(session.mode(), InputMode::KeyTips);
    assert!(page.press("Tab", Focus::Stage));
    assert!(page.press("ArrowRight", Focus::Stage));
    assert_eq!(session.key_tip_path().as_deref(), Some(""));
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.stamp().unwrap().model, model);
    for key in ["h", "o", "Escape", "o", "i"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.mode(), InputMode::Ready);
    assert!(session.last_refusal().is_none(), "{}", session.notice());
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.stamp().unwrap().model, model);
    assert_eq!(session.edit(), None);

    assert!(page.press("F10", Focus::Stage));
    for key in ["e", "s", "v", "Enter"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.mode(), InputMode::Ready);
    assert!(session.notice().contains("Copy worksheet cells"), "{}", session.notice());

    let alt = KeyInput {
        key: "Alt".into(),
        ctrl: false,
        alt: true,
        shift: false,
        meta: false,
        alt_graph: false,
        composing: false,
    };
    assert!(session.key(&alt, Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    session.key_released(&alt);
    assert_eq!(session.mode(), InputMode::KeyTips);
    assert!(page.press("q", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);

    assert!(page.press("F10", Focus::Stage));
    assert!(page.press("m", Focus::Stage));
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.mode(), InputMode::KeyTips);
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    assert!(page.press("j", Focus::Stage));
    assert_eq!(session.edit().unwrap().text, "j");
    assert!(!page.press("F10", Focus::Editor));
}

/// Native-only: drives a skin's numbered shortcuts in Classic and in a view made from the skin.
#[test]
fn a_skins_alt_digits_work_in_a_view_made_from_it_and_not_in_classic() {
    let page = Page::open();
    let session = page.session;
    // The digit in Classic is the Quick Access Toolbar's first place, whatever a skin binds to Alt+1.
    let first = || session.key_tip_choices().into_iter().find(|choice| choice.keys == "1").map(|choice| session.key_tip_label(&choice.tip));
    assert!(page.press("F10", Focus::Stage));
    assert_eq!(first().as_deref(), Some("Save"));
    assert!(page.press("Escape", Focus::Stage));

    let skin = serde_json::json!({
        "schema": "dna.skin/1",
        "id": "quick-access",
        "name": "Quick Access",
        "level": "workbook",
        "extends": "dna:default",
        "theme": { "base": "cockpit-dark", "density": "working" },
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [
                { "when": "view:classic && mode:ready", "chord": "Alt+1", "command": "grid.move-right" },
                { "when": "view:classic && mode:ready", "chord": "Alt+9", "command": "grid.move-down" }
            ]
        }
    });
    try_on(&page, &skin);
    assert!(!page.press("Alt+1", Focus::Stage), "Classic keeps Excel's keys");
    assert!(page.press("F10", Focus::Stage));
    assert_eq!(first().as_deref(), Some("Save"));
    assert!(page.press("Escape", Focus::Stage));

    make_view(&page);
    assert!(page.press("Alt+1", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 2)));
    assert!(page.press("Alt+9", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    session.command("arrange.discard-suggestion").unwrap();
    page.settle();
    assert!(!page.press("Alt+1", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
}

/// The name in the window of a command that a skin named for itself, once the skin is a view.
fn own(view: &str, command: &'static str) -> &'static str {
    dna_skin_runtime::definition::own_command(&ViewId(view.into()), command).leak()
}

fn try_on(page: &Page, skin: &serde_json::Value) {
    let command = dna_kit::commands::CommandId::new("studio.try-on");
    page.session.run(&dna_kit::Invocation { command, args: skin.clone() }).unwrap();
    page.settle();
}

/// The skin that is tried on, as a view of its own.
fn make_view(page: &Page) {
    page.session.command("studio.make-view").unwrap();
    page.settle();
}

/// Native-only: drives Home Borders through Classic and checks authored workbook styles.
#[test]
fn classic_all_borders_authors_each_edge_and_undoes_in_one_step() {
    let page = Page::open();
    let session = page.session;
    let before = session.stamp().unwrap().model;
    session.select_cell(page.at(2, 2));
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    for key in ["F10", "h", "b", "a"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.mode(), InputMode::Ready);
    assert!(session.stamp().unwrap().model > before);
    let four_edges = |at| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let styles = host.styles();
            let style = host.cell_style(at);
            styles.cell_formats.get(style as usize)
                .and_then(|format| format.border_id)
                .and_then(|id| styles.borders.get(id as usize))
                .is_some_and(|border| [&border.top, &border.right, &border.bottom, &border.left]
                    .into_iter().all(|edge| edge.as_ref().and_then(|edge| edge.style.as_deref()) == Some("thin")))
        })
    };
    for row in 2..=3 {
        for column in 2..=3 {
            assert!(four_edges(page.at(row, column).cell().unwrap()));
        }
    }
    assert!(!four_edges(page.at(4, 4).cell().unwrap()));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(!four_edges(page.at(2, 2).cell().unwrap()));
    assert!(!four_edges(page.at(3, 3).cell().unwrap()));
}

/// Native-only: drives the outline shortcut through Classic and checks the authored edge positions.
#[test]
fn classic_outline_border_keeps_inside_borders_and_undoes_once() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(3, 3));
    page.settle();
    for key in ["F10", "h", "b", "a"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown", "Shift+ArrowDown"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    let edges = |row, column| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            calc_host::border_for_style(host.styles(), host.cell_style(at))
                .unwrap()
                .map_or([false; 4], |border| {
                    [&border.top, &border.right, &border.bottom, &border.left]
                        .map(|edge| edge.as_ref().and_then(|edge| edge.style.as_deref()) == Some("thin"))
                })
        })
    };
    assert_eq!(edges(1, 2), [false, false, true, false]);
    assert_eq!(edges(2, 2), [true, false, false, true]);
    assert_eq!(edges(2, 3), [true, false, true, false]);
    assert_eq!(edges(4, 4), [false, true, true, false]);
    assert_eq!(edges(3, 3), [true; 4]);
    assert_eq!(edges(1, 1), [false; 4]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(edges(1, 2), [false; 4]);
    assert_eq!(edges(2, 2), [false; 4]);
    assert_eq!(edges(4, 4), [false; 4]);
    assert_eq!(edges(2, 3), [false, false, true, false]);
    assert_eq!(edges(3, 3), [true; 4]);
}

/// Native-only: checks the shared edge authored on both cells through the Classic Deck.
#[test]
fn classic_home_outside_borders_updates_and_restores_neighbour_edges() {
    use calc_host::{EdgeChange, EdgeLine, EdgeWeight, EdgesPatch, FillColor, FormatPatch, WorkbookCommand};
    use calc_host::value::GridArea;

    let page = Page::open();
    let old_edge = page.at(1, 2).cell().unwrap();
    page.host.with_session(SelectionCause::History, |book| {
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::FormatCells {
            areas: vec![GridArea::cell(old_edge)],
            patch: FormatPatch {
                edges: Some(EdgesPatch {
                    bottom: Some(EdgeChange {
                        line: Some(EdgeLine::Continuous),
                        weight: Some(EdgeWeight::Thick),
                        color: Some(FillColor::Rgb("CC2200".into())),
                        tint: None,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        }));
        assert!(receipt.error.is_none());
    });
    let edges = |row, column| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            calc_host::border_for_style(host.styles(), host.cell_style(at))
                .unwrap()
                .map_or_else(|| [None, None, None, None], |border| {
                    [&border.top, &border.right, &border.bottom, &border.left]
                        .map(|edge| edge.as_ref().and_then(|edge| edge.style.clone()))
                })
        })
    };
    assert_eq!(edges(1, 2)[2].as_deref(), Some("thick"));
    page.session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown", "Shift+ArrowDown", "F10", "h", "b", "s"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(edges(2, 2)[0].as_deref(), Some("thin"));
    assert_eq!(edges(1, 2)[2].as_deref(), Some("thin"));
    assert_eq!(edges(2, 1)[1].as_deref(), Some("thin"));
    assert_eq!(edges(3, 5)[3].as_deref(), Some("thin"));
    assert_eq!(edges(5, 3)[0].as_deref(), Some("thin"));
    assert_eq!(edges(3, 3), [None, None, None, None]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(edges(1, 2)[2].as_deref(), Some("thick"));
    assert_eq!(edges(2, 2), [None, None, None, None]);
    assert_eq!(edges(2, 1), [None, None, None, None]);
    assert_eq!(edges(3, 5), [None, None, None, None]);
    assert_eq!(edges(5, 3), [None, None, None, None]);
}

/// Native-only: validates the authored shared edges after removing one cell's borders from a range.
#[test]
fn classic_home_no_border_removes_only_the_selected_cells_shared_boundaries() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["Shift+ArrowRight", "Shift+ArrowDown", "F10", "h", "b", "a"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    let edges = |row, column| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            calc_host::border_for_style(host.styles(), host.cell_style(at))
                .unwrap()
                .map_or([false; 4], |border| {
                    [&border.top, &border.right, &border.bottom, &border.left]
                        .map(|edge| edge.as_ref().and_then(|edge| edge.style.as_deref()) == Some("thin"))
                })
        })
    };
    assert_eq!(edges(2, 2), [true; 4]);
    assert_eq!(edges(1, 2), [false, false, true, false]);
    session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["F10", "h", "b", "n"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(edges(2, 2), [false; 4]);
    assert_eq!(edges(1, 2), [false; 4]);
    assert_eq!(edges(2, 1), [false; 4]);
    assert_eq!(edges(2, 3), [true, true, true, false]);
    assert_eq!(edges(3, 2), [false, true, true, true]);
    assert_eq!(edges(3, 3), [true; 4]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(edges(2, 2), [true; 4]);
    assert_eq!(edges(2, 3), [true; 4]);
    assert_eq!(edges(3, 2), [true; 4]);
    assert_eq!(edges(1, 2), [false, false, true, false]);
}

/// Native-only: routes the four Home borders through Classic and inspects their shared edges.
#[test]
fn classic_home_borders_apply_one_selected_side_and_its_opposite_edge() {
    let page = Page::open();
    page.session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown", "Shift+ArrowDown"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    let edges = |(row, column)| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            calc_host::border_for_style(host.styles(), host.cell_style(at))
                .unwrap()
                .map_or([false; 4], |border| {
                    [&border.top, &border.right, &border.bottom, &border.left]
                        .map(|edge| edge.as_ref().and_then(|edge| edge.style.as_deref()) == Some("thin"))
                })
        })
    };
    for (tip, at, side, neighbour, opposite) in [
        ("p", (2, 3), 0, (1, 3), 2),
        ("o", (4, 3), 2, (5, 3), 0),
        ("l", (3, 2), 3, (3, 1), 1),
        ("r", (3, 4), 1, (3, 5), 3),
    ] {
        for key in ["F10", "h", "b", tip] {
            assert!(page.press(key, Focus::Stage), "{key}");
        }
        let expected = |side| -> [bool; 4] { std::array::from_fn(|index| side == index) };
        assert_eq!(edges(at), expected(side), "selected side {tip}");
        assert_eq!(edges(neighbour), expected(opposite), "shared side {tip}");
        assert_eq!(edges((3, 3)), [false; 4]);
        assert_eq!(edges((1, 1)), [false; 4]);
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(edges(at), [false; 4]);
        assert_eq!(edges(neighbour), [false; 4]);
    }
}

/// Native-only: verifies the thick outline and retained inside edges through the Classic Deck.
#[test]
fn classic_thick_outside_borders_keep_the_inside_lines_and_undo_to_thin() {
    let page = Page::open();
    page.session.select_cell(page.at(2, 2));
    page.settle();
    for key in [
        "Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown", "Shift+ArrowDown", "F10", "h", "b", "a",
    ] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    let edges = |row, column| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            let border = calc_host::border_for_style(host.styles(), host.cell_style(at))
                .unwrap()
                .expect("there is an authored border");
            [&border.top, &border.right, &border.bottom, &border.left].map(|edge| {
                edge.as_ref().and_then(|edge| edge.style.clone()).unwrap_or_default()
            })
        })
    };
    assert_eq!(edges(2, 2), ["thin"; 4]);
    for key in ["F10", "h", "b", "t"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(edges(2, 2), ["thick", "thin", "thin", "thick"]);
    assert_eq!(edges(1, 2), ["", "", "thick", ""]);
    assert_eq!(edges(4, 4), ["thin", "thick", "thick", "thin"]);
    assert_eq!(edges(3, 3), ["thin"; 4]);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(edges(2, 2), ["thin"; 4]);
    assert_eq!(edges(1, 2), ["", "", "thin", ""]);
}

/// Native-only: verifies the horizontal Home Borders presets against the authored styles.
#[test]
fn classic_horizontal_border_presets_change_the_matching_neighbors_in_one_undo() {
    let page = Page::open();
    page.session.select_cell(page.at(2, 2));
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    let horizontal = |row, column| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = page.at(row, column).cell().unwrap();
            let border = calc_host::border_for_style(host.styles(), host.cell_style(at)).unwrap();
            [border.and_then(|b| b.top.as_ref()), border.and_then(|b| b.bottom.as_ref())]
                .map(|edge| edge.and_then(|edge| edge.style.clone()).unwrap_or_default())
        })
    };

    // On a one-row selection the two selected edges must end up in the same cell style.
    for (tip, top, bottom) in [
        ("b", "", "double"),
        ("h", "", "thick"),
        ("d", "thin", "thin"),
        ("c", "thin", "thick"),
        ("u", "thin", "double"),
    ] {
        for key in ["F10", "h", "b", tip] {
            assert!(page.press(key, Focus::Stage), "{tip}: {key}");
        }
        assert_eq!(horizontal(2, 3), [top, bottom], "{tip}");
        assert_eq!(horizontal(1, 3), ["", top], "{tip}");
        assert_eq!(horizontal(3, 3), [bottom, ""], "{tip}");
        assert_eq!(horizontal(2, 5), ["", ""], "{tip}");
        assert_eq!(page.session.active(), Some(page.at(2, 2)));
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(horizontal(2, 3), ["", ""], "{tip}");
        assert_eq!(horizontal(1, 3), ["", ""], "{tip}");
        assert_eq!(horizontal(3, 3), ["", ""], "{tip}");
    }
}

/// Native-only: drives workbook clipboard commands through the real host.
#[test]
fn classic_paste_values_gives_the_result_at_the_paste_as_one_edit() {
    let page = Page::open();
    let session = page.session;
    session.begin_edit(page.at(1, 1), Some("=21*2".into()));
    session.commit_edit();
    page.settle();
    session.begin_edit(page.at(1, 2), Some("'001".into()));
    session.commit_edit();
    page.settle();
    session.select_cell(page.at(1, 1));
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "42");
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Ctrl+c", Focus::Stage));

    page.host.with_session(SelectionCause::Open, |host| {
        let receipt = host.dispatch(SkinIntent::EnterCell {
            at: page.at(1, 1).cell().unwrap(),
            text: "=20*2".into(),
        });
        assert!(receipt.error.is_none());
    });
    page.settle();
    session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["F10", "h", "v", "v"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    // The copied cell as it is now (Excel 16.0.20729, 1 January 2027).
    assert_eq!(page.shown(page.at(2, 2)), "40");
    assert_eq!(page.shown(page.at(2, 3)), "001");
    assert_eq!(session.entry(), "40");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(2, 3)), "");
    assert_eq!(page.shown(page.at(1, 1)), "40");

    for key in ["F10", "e", "s", "v", "Enter"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.entry(), "40");
}

/// Native-only: drives workbook clipboard commands through the real host.
#[test]
fn classic_paste_formulas_translates_references_at_the_destination() {
    let page = Page::open();
    let session = page.session;
    session.begin_edit(page.at(1, 2), Some("=A1+$A$1".into()));
    session.commit_edit();
    page.settle();
    assert!(page.press("Ctrl+c", Focus::Stage));
    session.select_cell(page.at(3, 3));
    page.settle();
    for key in ["F10", "h", "v", "f"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.entry(), "=B3+$A$1");
}

/// Native-only: drives workbook clipboard commands through the real host.
#[test]
fn classic_transpose_rotates_entries_and_preserves_formats_on_blank_cells() {
    use calc_host::value::GridArea;
    use calc_host::{FormatPatch, WorkbookCommand};

    let page = Page::open();
    let session = page.session;
    let format = |at: Key| {
        page.host.with_session(SelectionCause::Open, |host| {
            let receipt = host.dispatch(SkinIntent::Command(WorkbookCommand::FormatCells {
                areas: vec![GridArea::cell(at.cell().unwrap())],
                patch: FormatPatch {
                    number_format: Some("0.00".into()),
                    ..Default::default()
                },
            }));
            assert!(receipt.error.is_none());
        });
        page.settle();
    };
    let transpose = |to| {
        assert!(page.press("Ctrl+c", Focus::Stage));
        session.select_cell(to);
        page.settle();
        for key in ["F10", "h", "v", "t"] {
            assert!(page.press(key, Focus::Stage), "{key}");
        }
    };
    let number_format = |at: Key| {
        page.host.with_session(SelectionCause::Open, |host| {
            host.host().number_format(at.cell().unwrap()).map(str::to_owned)
        })
    };
    for (at, text) in [(page.at(1, 1), "7"), (page.at(1, 2), "8")] {
        session.begin_edit(at, Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    format(page.at(1, 2));
    assert_eq!(number_format(page.at(1, 2)).as_deref(), Some("0.00"));
    session.select_cell(page.at(1, 1));
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    transpose(page.at(3, 4));
    assert_eq!(page.shown(page.at(3, 4)), "7");
    assert_eq!(page.shown(page.at(4, 4)), "8");
    assert_eq!(number_format(page.at(4, 4)).as_deref(), Some("0.00"));
    assert_eq!(page.shown(page.at(3, 5)), "");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(3, 4)), "");
    assert_eq!(page.shown(page.at(4, 4)), "");

    let (source, target) = (page.at(5, 1), page.at(5, 4));
    format(source);
    session.select_cell(source);
    page.settle();
    transpose(target);
    assert_eq!(page.shown(target), "");
    assert_eq!(number_format(target).as_deref(), Some("0.00"));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_ne!(number_format(target).as_deref(), Some("0.00"));
}

/// Native-only: exercises Home Paste choices through the same workbook clipboard as Paste Special.
#[test]
fn classic_home_paste_menu_keeps_value_formula_and_format_choices_distinct() {
    let page = Page::open();
    let session = page.session;
    let (source, target) = (page.at(2, 1), page.at(4, 5));
    for (at, text) in [
        (page.at(1, 1), "5"),
        (page.at(3, 5), "9"),
        (source, "=A1+1"),
        (target, "3"),
    ] {
        session.begin_edit(at, Some(text.into()));
        session.commit_edit();
        page.settle();
    }
    page.host.with_session(SelectionCause::Open, |book| {
        let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::FormatCells {
            areas: vec![calc_host::value::GridArea::cell(source.cell().unwrap())],
            patch: calc_host::FormatPatch {
                number_format: Some("0.00".into()),
                ..Default::default()
            },
        }));
        assert!(receipt.error.is_none(), "{:?}", receipt.error);
    });
    session.select_cell(source);
    page.settle();
    for key in ["F10", "h", "b", "a", "Ctrl+c"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    session.select_cell(target);
    page.settle();
    let read = || {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let at = target.cell().unwrap();
            let is_formula = matches!(host.model().cell(at), Some(calc_host::CellInput::Formula(_)));
            let format = host.number_format(at).map(str::to_owned);
            let border = calc_host::border_for_style(host.styles(), host.cell_style(at)).unwrap();
            let has_border = border.is_some_and(|border| {
                border
                    .bottom
                    .as_ref()
                    .is_some_and(|edge| edge.style.as_deref() == Some("thin"))
            });
            (is_formula, format, has_border)
        })
    };
    let before = read();
    for (tip, is_formula, shown, border) in [
        ("a", false, "6", false),
        ("o", true, "10", false),
        ("r", false, "3", true),
        ("b", true, "10", false),
        ("p", true, "10", true),
    ] {
        for key in ["F10", "h", "v", tip] {
            assert!(page.press(key, Focus::Stage), "{tip}: {key}");
        }
        let (actual_formula, format, actual_border) = read();
        assert_eq!(format.as_deref(), Some("0.00"), "{tip}");
        assert_eq!((actual_formula, actual_border), (is_formula, border), "{tip}");
        assert_eq!(page.shown(target), shown, "{tip}");
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(page.shown(target), "3", "{tip}");
        assert_eq!(read(), before, "{tip}");
    }
    for key in ["F10", "h", "v", "n"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(read().0);
    assert_eq!(page.shown(target), "6");
    session.begin_edit(page.at(1, 1), Some("7".into()));
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(target), "8");
}

/// Native-only: interleaves a real host edit between a paste preview and its commit.
#[test]
fn classic_paste_refuses_if_the_host_changes_after_preview() {
    let page = Page::open();
    let session = page.session;
    session.begin_edit(page.at(1, 1), Some("42".into()));
    session.commit_edit();
    page.settle();
    assert!(page.press("Ctrl+c", Focus::Stage));
    session.select_cell(page.at(2, 2));
    page.settle();
    session.command("classic.paste-values").unwrap();
    let preview = page.sent.borrow_mut().pop_front().expect("paste preview");
    session.deliver(page.port.handle(preview));
    assert_eq!(session.seam(), Seam::Committing);

    page.host.with_session(SelectionCause::Open, |host| {
        let receipt = host.dispatch(SkinIntent::EnterCell {
            at: page.at(2, 2).cell().unwrap(),
            text: "99".into(),
        });
        assert!(receipt.error.is_none());
    });
    page.settle();

    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::Conflict { .. })));
    assert_eq!(page.shown(page.at(2, 2)), "99");
}

/// Native-only: Ctrl+arrow navigation and extension use current workbook runs through the shell.
#[test]
fn classic_control_arrows_traverse_data_runs_without_editing_the_workbook() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for (row, column) in [(1, 1), (1, 2), (1, 5), (1, 6), (4, 1)] {
        session.begin_edit(page.at(row, column), Some("1".into()));
        session.commit_edit();
        page.settle();
    }
    let start = page.at(1, 1);
    session.select_cell(start);
    page.settle();
    let model = session.stamp().unwrap().model;

    for column in [2, 5, 6, 16_384] {
        assert!(page.press("Ctrl+ArrowRight", Focus::Stage));
        let at = page.at(1, column);
        assert_eq!(session.active(), Some(at));
        assert_eq!(
            session.selection().unwrap().target,
            SourceRef::Cells { sheet: page.sheet, areas: vec![Area(at, at)] },
        );
    }
    for column in [6, 5, 2, 1] {
        assert!(page.press("Ctrl+ArrowLeft", Focus::Stage));
        assert_eq!(session.active(), Some(page.at(1, column)));
    }
    assert!(page.press("Ctrl+ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(4, 1)));
    assert!(page.press("Ctrl+ArrowUp", Focus::Stage));
    assert_eq!(session.active(), Some(start));

    for column in [2, 5] {
        assert!(page.press("Ctrl+Shift+ArrowRight", Focus::Stage));
        assert_eq!(session.active(), Some(start));
        assert_eq!(
            session.selection().unwrap().target,
            SourceRef::Cells { sheet: page.sheet, areas: vec![Area(start, page.at(1, column))] },
        );
    }
    assert!(page.press("Ctrl+Shift+ArrowLeft", Focus::Stage));
    assert_eq!(
        session.selection().unwrap().target,
        SourceRef::Cells { sheet: page.sheet, areas: vec![Area(start, page.at(1, 2))] },
    );
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: drives the Classic command and checks host-confirmed selection changes.
#[test]
fn classic_control_period_cycles_the_active_cell_around_one_selection() {
    let page = Page::open();
    let session = page.session;
    let top_left = page.at(2, 2);
    session.select_cell(top_left);
    page.settle();
    for key in ["Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    let selected = session.selection().unwrap().target;
    let model = session.stamp().unwrap().model;
    for corner in [page.at(2, 4), page.at(3, 4), page.at(3, 2), top_left] {
        assert!(page.press("Ctrl+.", Focus::Stage));
        assert_eq!(session.active(), Some(corner));
        assert_eq!(session.selection().unwrap().target, selected);
    }
    assert_eq!(session.stamp().unwrap().model, model);

    assert!(page.press("ArrowUp", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    for corner in [page.at(1, 4), page.at(1, 2)] {
        assert!(page.press("Ctrl+.", Focus::Stage));
        assert_eq!(session.active(), Some(corner));
    }
}

/// Native-only: drives the workbook page's key dispatch against CalcHost.
#[test]
fn classic_f2_switches_the_formula_draft_between_edit_and_enter() {
    let page = Page::open();
    let session = page.session;
    let at = page.at(2, 2);
    session.select_cell(at);
    page.settle();
    assert!(page.press("F2", Focus::Stage));
    session.edit_text("=1+".into());
    let stamp = session.stamp().unwrap();
    let selection = session.selection();
    assert_eq!(session.mode(), dna_kit::InputMode::Edit);
    // Excel goes to Enter and never straight to Point (dc-kiafv).
    assert!(page.press("F2", Focus::Editor));
    assert_eq!(session.mode(), dna_kit::InputMode::Enter);
    assert_eq!(session.edit().unwrap().at, at);
    assert_eq!(session.entry(), "=1+");
    assert!(page.press("F2", Focus::Editor));
    assert_eq!(session.mode(), dna_kit::InputMode::Edit);
    assert_eq!(session.entry(), "=1+");
    assert_eq!(session.selection(), selection);
    assert_eq!(session.stamp(), Some(stamp));
}

/// Native-only: dispatches Classic's in-edit anchor chord with a workbook-backed draft.
#[test]
fn classic_f4_cycles_formula_anchors_without_committing() {
    let page = Page::open();
    let session = page.session;
    let at = page.at(2, 2);
    session.select_cell(at);
    page.settle();
    assert!(page.press("F2", Focus::Stage));
    session.edit_text("=A1".into());
    let stamp = session.stamp();
    for expected in ["=$A$1", "=A$1", "=$A1", "=A1"] {
        assert!(page.press("F4", Focus::Editor));
        assert_eq!(session.entry(), expected);
        assert_eq!(session.stamp(), stamp);
    }
    assert!(page.press("Escape", Focus::Editor));
    assert_eq!(session.active(), Some(at));
    assert_eq!(session.entry(), "");
    assert_eq!(session.stamp(), stamp);
}

/// Native-only: F8 latches rectangular expansion in the Classic command table.
#[test]
fn classic_extend_mode_retains_its_anchor_and_exits_on_escape() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let anchor = page.at(2, 2);
    session.select_cell(anchor);
    page.settle();
    let model = session.stamp().unwrap().model;
    assert!(page.press("F8", Focus::Stage));
    assert!(page.press("ArrowRight", Focus::Stage));
    assert!(page.press("ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(anchor));
    assert_eq!(
        session.selection().unwrap().target,
        SourceRef::Cells { sheet: page.sheet, areas: vec![Area(anchor, page.at(3, 3))] },
    );

    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.active(), Some(anchor));
    assert_eq!(
        session.selection().unwrap().target,
        SourceRef::Cells { sheet: page.sheet, areas: vec![Area(anchor, page.at(3, 3))] },
    );
    assert!(page.press("ArrowLeft", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 1)));

    assert!(page.press("F8", Focus::Stage));
    assert!(page.press("F8", Focus::Stage));
    assert!(page.press("ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(3, 1)));

    assert!(page.press("F8", Focus::Stage));
    let classic = session.view();
    session.show(ViewId("notebook".into()));
    session.show(classic);
    assert!(page.press("ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(3, 2)));
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: exercises Shift+F8 and the worksheet command table through the workbook port.
#[test]
fn classic_add_mode_moves_and_extends_a_new_area_beside_the_original_selection() {
    use calc_skin::{SourceRef, grid::Area};
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    let original = page.at(1, 1);
    let clicked = page.at(2, 3);
    let model = session.stamp().unwrap().model;
    assert!(page.press("F8", Focus::Stage));
    assert!(page.press("Shift+F8", Focus::Stage));
    assert!(session.adding_selection());
    assert!(!session.extending_selection());
    session.run(&dna_kit::Invocation {
        command: CommandId::new("grid.add-selection"),
        args: serde_json::json!(clicked),
    }).unwrap();
    page.settle();
    for chord in ["ArrowRight", "ArrowRight", "Shift+ArrowDown"] {
        assert!(page.press(chord, Focus::Stage));
    }
    let added = Area(page.at(2, 5), page.at(3, 5));
    let expected = SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(original, original), Area(clicked, clicked), added],
    };
    assert_eq!(session.selection().unwrap().target, expected);
    assert!(page.press("Escape", Focus::Stage));
    assert!(!session.adding_selection());
    assert_eq!(session.selection().unwrap().target, expected);
    assert_eq!(session.stamp().unwrap().model, model);

    assert!(page.press("Shift+F8", Focus::Stage));
    assert!(page.press("Shift+F8", Focus::Stage));
    assert!(!session.adding_selection());
    assert!(page.press("Shift+F8", Focus::Stage));
    session.show(ViewId("notebook".into()));
    assert!(!session.adding_selection());
}

/// Native-only: shows the End flag at the worksheet command boundary and takes the next arrow to a data edge.
#[test]
fn classic_end_mode_consumes_one_arrow_and_can_extend() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for column in [1, 2, 5] {
        session.begin_edit(page.at(1, column), Some(column.to_string()));
        session.commit_edit();
        page.settle();
    }
    session.select_cell(page.at(1, 1));
    page.settle();
    let before = session.stamp().unwrap().model;

    assert!(page.press("End", Focus::Stage));
    assert!(page.press("ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 2)));
    assert!(page.press("ArrowRight", Focus::Stage));
    let anchor = page.at(1, 3);
    assert_eq!(session.active(), Some(anchor));

    assert!(page.press("End", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(anchor));
    assert_eq!(
        session.selection().unwrap().target,
        SourceRef::Cells { sheet: page.sheet, areas: vec![Area(anchor, page.at(1, 5))] },
    );

    assert!(page.press("End", Focus::Stage));
    assert!(page.press("Escape", Focus::Stage));
    assert!(page.press("ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 3)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: navigation uses the workbook panes and occupied extent without creating history.
#[test]
fn classic_home_and_end_navigate_the_worksheet_boundaries() {
    let page = Page::open();
    let session = page.session;
    for at in [page.at(1, 1), page.at(1, 5), page.at(5, 2)] {
        session.begin_edit(at, Some("1".into()));
        session.commit_edit();
        page.settle();
    }
    session.select_cell(page.at(2, 2));
    page.settle();
    for key in ["F10", "w", "f", "f"] {
        assert!(page.press(key, Focus::Stage));
    }
    let before = session.stamp().unwrap().model;
    session.select_cell(page.at(5, 5));
    page.settle();

    assert!(page.press("Home", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(5, 2)));
    assert!(page.press("Ctrl+Home", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert!(page.press("Ctrl+End", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(5, 5)));

    session.select_cell(page.at(1, 1));
    page.settle();
    assert!(page.press("End", Focus::Stage));
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 5)));
    assert!(page.press("End", Focus::Stage));
    assert!(page.press("Home", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(5, 5)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: uses the Classic key map, workbook batches and the real geometry query.
#[test]
fn classic_home_hide_columns_updates_worksheet_geometry_and_undo() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    session.select_cell(page.at(1, 2));
    page.settle();
    let hidden = |column| {
        let Live::Ready(answer) = session.read(geometry) else {
            panic!("worksheet geometry did not arrive");
        };
        answer.body.columns.iter().any(|&(first, last, _, hidden)| {
            (first..=last).contains(&column) && hidden
        })
    };
    assert!(!hidden(2));
    for key in ["F10", "h", "o", "u", "c"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(hidden(2));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(!hidden(2));

    let (second, fourth) = (page.at(1, 2), page.at(1, 4));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells {
            sheet: page.sheet,
            areas: vec![Area(second, second), Area(fourth, fourth)],
        },
        active: Some(second),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    assert!(page.press("Ctrl+0", Focus::Stage));
    assert!(hidden(2) && !hidden(3) && hidden(4));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(!hidden(2) && !hidden(4));
}

/// Native-only: sends the visible-selection chord to the real worksheet service.
#[test]
fn classic_visible_cells_intersects_the_selection_with_visible_rows_and_columns() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(3, 3));
    page.settle();
    assert!(page.press("Ctrl+9", Focus::Stage));
    session.select_cell(page.at(2, 3));
    page.settle();
    assert!(page.press("Ctrl+0", Focus::Stage));

    let (hidden, left, right) = (page.at(3, 2), page.at(4, 2), page.at(4, 4));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(hidden, right)] },
        active: Some(hidden),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Alt+;", Focus::Stage));
    let selection = session.selection().unwrap();
    assert_eq!(selection.active, Some(left));
    assert_eq!(selection.target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(left, left), Area(right, right)],
    });
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives the chord in a worksheet with a filter and collapsed outlines.
#[test]
fn classic_visible_cells_skips_filtered_rows_and_collapsed_outline_detail() {
    use calc_host::value::{CellKey, GridArea};
    use calc_host::{FilterChange, FilterCriteria, OutlineChange, WorkbookCommand};
    use calc_skin::{Selection, SourceRef, grid::Area};

    let mut workbook = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let id = workbook.host().sheets()[0].id();
    let cell = |row| CellKey::new(id, row, 1).unwrap();
    for (row, text) in [(1, "Region"), (2, "North"), (3, "South"), (4, "North"), (5, "North")] {
        let receipt = workbook.dispatch(SkinIntent::EnterCell { at: cell(row), text: text.into() });
        assert!(receipt.accepted(), "{receipt:?}");
    }
    let revision = workbook.host().revision().get();
    let receipt = workbook.dispatch(SkinIntent::Command(WorkbookCommand::AutoFilter {
        sheet: id,
        revision,
        change: FilterChange::EnableColumn {
            column: 1,
            area: GridArea::new(cell(1), cell(5)).unwrap(),
            criteria: Some(FilterCriteria::Values { values: vec!["North".into()], blank: false }),
        },
    }));
    assert!(receipt.accepted(), "{receipt:?}");

    let change_outline = |workbook: &mut HostSession, rows, change| {
        let revision = workbook.host().revision().get();
        let receipt = workbook.dispatch(SkinIntent::Command(WorkbookCommand::Outline {
            sheet: id, rows, revision, change,
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    };
    for (rows, index) in [(true, 4), (false, 2)] {
        change_outline(&mut workbook, rows, OutlineChange::Group { first: index, last: index });
        change_outline(&mut workbook, rows, OutlineChange::Detail {
            first: index, last: index, level: Some(1), show: false,
        });
    }

    let page = Page::from_workbook(workbook);
    let session = page.session;
    let (first, last) = (page.at(2, 1), page.at(5, 3));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells {
            sheet: page.sheet,
            areas: vec![Area(first, last)],
        },
        active: Some(first),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Alt+;", Focus::Stage));
    let selection = session.selection().unwrap();
    assert_eq!(selection.active, Some(first));
    assert_eq!(
        selection.target,
        SourceRef::Cells {
            sheet: page.sheet,
            areas: vec![
                Area(page.at(2, 1), page.at(2, 1)),
                Area(page.at(2, 3), page.at(2, 3)),
                Area(page.at(5, 1), page.at(5, 1)),
                Area(page.at(5, 3), page.at(5, 3)),
            ],
        }
    );
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives a full-width selection through the shell's normal query budget.
#[test]
fn classic_visible_cells_can_select_across_an_entire_row() {
    use calc_host::value::MAX_COLUMNS;
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 3));
    page.settle();
    assert!(page.press("Ctrl+0", Focus::Stage));

    let (first, last) = (page.at(2, 1), page.at(2, MAX_COLUMNS));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, last)] },
        active: Some(first),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Alt+;", Focus::Stage));
    let selection = session.selection().unwrap();
    assert_eq!(selection.active, Some(first));
    assert_eq!(selection.target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(first, page.at(2, 2)), Area(page.at(2, 4), last)],
    });
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: sends Classic's area navigation chords through the real shell and worksheet port.
#[test]
fn classic_cycles_the_active_cell_between_disjoint_areas() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let (left, middle, right) = (page.at(2, 2), page.at(5, 6), page.at(8, 10));
    let target = SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(left, page.at(3, 3)), Area(middle, page.at(6, 7)), Area(right, page.at(9, 11))],
    };
    session.select(Selection {
        seq: 0,
        target: target.clone(),
        active: Some(page.at(6, 7)),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;

    assert!(page.press("Ctrl+Alt+ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(right));
    assert_eq!(session.selection().unwrap().target, target);
    assert!(page.press("Ctrl+Alt+ArrowLeft", Focus::Stage));
    assert_eq!(session.active(), Some(middle));
    assert_eq!(session.selection().unwrap().target, target);
    assert!(page.press("Ctrl+Alt+ArrowLeft", Focus::Stage));
    assert_eq!(session.active(), Some(left));
    assert_eq!(session.selection().unwrap().target, target);
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives arrows through the shell over authored hidden worksheet axes.
#[test]
fn classic_arrows_skip_hidden_rows_and_columns() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(3, 2));
    page.settle();
    assert!(page.press("Ctrl+9", Focus::Stage));
    session.select_cell(page.at(2, 3));
    page.settle();
    assert!(page.press("Ctrl+0", Focus::Stage));
    session.select_cell(page.at(2, 2));
    page.settle();
    let revision = session.stamp().unwrap().model;

    for (key, row, column) in [
        ("ArrowDown", 4, 2),
        ("ArrowRight", 4, 4),
        ("ArrowUp", 2, 4),
        ("ArrowLeft", 2, 2),
    ] {
        assert!(page.press(key, Focus::Stage));
        assert_eq!(session.active(), Some(page.at(row, column)), "{key}");
    }
    let start = page.at(2, 2);
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(start));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(start, page.at(4, 2))],
    });
    assert!(page.press("Shift+ArrowUp", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(start, start)],
    });
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: sends an arrow and the next typed key before settling the workbook port.
#[test]
fn classic_arrow_then_typing_uses_the_destination_before_the_worker_replies() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(2, 2));
    page.settle();
    let revision = session.stamp().unwrap().model;
    let key = |key: &str| session.key(&KeyInput {
        key: key.into(),
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
        alt_graph: false,
        composing: false,
    }, Focus::Stage);

    assert!(key("ArrowDown"));
    assert!(key("x"));
    page.settle();
    let draft = session.edit().unwrap();
    assert_eq!(draft.at, page.at(3, 2));
    assert_eq!(draft.text, "x");
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives Shift+Space through the Classic command table and workbook service.
#[test]
fn classic_shift_space_selects_every_column_of_the_selected_rows() {
    use calc_host::value::MAX_COLUMNS;
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let (first, active) = (page.at(2, 2), page.at(3, 3));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, active)] },
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Shift+ ", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    let selection = session.selection().unwrap();
    assert_eq!(selection.active, Some(active));
    assert_eq!(selection.target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(page.at(2, 1), page.at(3, MAX_COLUMNS))],
    });
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives Ctrl+Space through the shell workbook service.
#[test]
fn classic_ctrl_space_expands_a_worksheet_rectangle_to_full_columns() {
    use calc_host::value::MAX_ROWS;
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let (first, active) = (page.at(2, 2), page.at(3, 3));
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, active)] },
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+ ", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    let selection = session.selection().unwrap();
    assert_eq!(selection.active, Some(active));
    assert_eq!(selection.target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(page.at(1, 2), page.at(MAX_ROWS, 3))],
    });
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: opens the table fixture through the shell workbook service.
#[test]
fn classic_ctrl_space_expands_a_table_column_in_three_presses() {
    use calc_host::value::MAX_ROWS;
    use calc_skin::{SourceRef, grid::Area};

    let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/pivot/m5-structure/base-table.xlsx");
    let workbook = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    let page = Page::from_workbook(workbook);
    let session = page.session;
    let active = page.at(5, 3);
    session.select_cell(active);
    page.settle();
    let revision = session.stamp().unwrap().model;

    for (first, last) in [(3, 14), (2, 14), (1, MAX_ROWS)] {
        assert!(page.press("Ctrl+ ", Focus::Stage));
        assert_eq!(session.mode(), InputMode::Ready);
        let selection = session.selection().unwrap();
        assert_eq!(selection.active, Some(active));
        assert_eq!(selection.target, SourceRef::Cells {
            sheet: page.sheet,
            areas: vec![Area(page.at(first, 3), page.at(last, 3))],
        });
    }
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: drives workbook sheet keys with a hidden worksheet between visible tabs.
#[test]
fn classic_sheet_keys_skip_hidden_worksheets_and_keep_the_view() {
    use calc_host::{SheetChange, WorkbookCommand};

    let mut workbook = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    for name in ["Hidden", "Last"] {
        assert!(workbook.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: None,
            change: SheetChange::Add { name: name.into() },
        })).accepted());
    }
    let hidden = workbook.host().sheets()[1].id();
    let last = Sheet::of(workbook.host().sheets()[2].id());
    assert!(workbook.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
        sheet: Some(hidden),
        change: SheetChange::Hide,
    })).accepted());

    let page = Page::from_workbook(workbook);
    let session = page.session;
    session.select_cell(page.at(1, 1));
    page.settle();
    let revision = session.stamp().unwrap().model;
    let view = session.view();
    assert!(page.press("Ctrl+PageDown", Focus::Stage));
    assert_eq!(session.active(), Some(Key(last.0, last.1, 1, 1)));
    assert!(page.press("Ctrl+PageDown", Focus::Stage));
    assert_eq!(session.active(), Some(Key(last.0, last.1, 1, 1)));
    assert!(page.press("Ctrl+Alt+PageUp", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.view(), view);
    assert_eq!(session.stamp().unwrap().model, revision);
}

/// Native-only: exercises sheet keys and the merge toggle through the Classic shell.
#[test]
fn classic_merge_selects_the_whole_starting_cell_on_sheet_switch() {
    use calc_skin::{SourceRef, grid::Area};
    let page = Page::open();
    let session = page.session;
    let anchor = page.at(1, 1);
    let merged = Area(anchor, page.at(2, 3));
    session.go_to("A1:C2".into());
    page.settle();
    session.command("classic.merge-center").unwrap();
    page.settle();
    assert!(page.press("Shift+F11", Focus::Stage));
    let other = session.summary().unwrap().sheets[0].sheet;
    assert_ne!(other, page.sheet);
    session.select_cell(Key(other.0, other.1, 1, 1));
    page.settle();
    let revision = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+PageDown", Focus::Stage));
    assert_eq!(session.active(), Some(anchor));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells { sheet: page.sheet, areas: vec![merged] });
    assert_eq!(session.stamp().unwrap().model, revision);
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    page.settle();
    let merges = || {
        let Live::Ready(answer) = session.read(geometry) else { panic!("missing geometry") };
        answer.body.merges
    };
    assert_eq!(merges(), [merged]);
    session.command("classic.merge-center").unwrap();
    page.settle();
    assert!(merges().is_empty());
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!(merges(), [merged]);
}

/// Native-only: drives Classic row visibility through the shell and real worksheet geometry.
#[test]
fn classic_visibility_hides_and_unhides_disjoint_rows_in_one_edit_each() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    let (first, second, fourth, fifth) = (page.at(1, 1), page.at(2, 1), page.at(4, 1), page.at(5, 1));
    let select = |active, areas| {
        session.select(Selection {
            seq: 0,
            target: SourceRef::Cells { sheet: page.sheet, areas },
            active: Some(active),
            grouped: Vec::new(),
            item: None,
        });
        page.settle();
    };
    let hidden = |row| {
        let Live::Ready(answer) = session.read(geometry) else {
            panic!("worksheet geometry did not arrive");
        };
        answer.body.rows.iter().any(|&(index, _, hidden)| index == row && hidden)
    };
    select(second, vec![Area(second, second), Area(fourth, fourth)]);
    assert!(page.press("Ctrl+9", Focus::Stage));
    assert!(hidden(2) && !hidden(3) && hidden(4));
    select(first, vec![Area(first, fifth)]);
    assert!(page.press("Ctrl+Shift+(", Focus::Stage));
    assert!(!hidden(2) && !hidden(4));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(hidden(2) && !hidden(3) && hidden(4));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(!hidden(2) && !hidden(4));
}

/// Native-only: drives the column reveal chord after a Classic Deck hide using the live geometry.
#[test]
fn classic_visibility_unhides_columns_inside_the_selection() {
    let page = Page::open();
    let session = page.session;
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    session.select_cell(page.at(1, 2));
    page.settle();
    let hidden = || {
        let Live::Ready(answer) = session.read(geometry) else {
            panic!("worksheet geometry did not arrive");
        };
        answer.body.columns.iter().any(|&(first, last, _, hidden)| (first..=last).contains(&2) && hidden)
    };
    for key in ["F10", "h", "o", "u", "c"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert!(hidden());
    session.go_to("A1:C1".into());
    page.settle();
    assert!(page.press("Ctrl+Shift+)", Focus::Stage));
    assert!(!hidden());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert!(hidden());
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn classic_shift_selects_a_rectangle_and_delete_clears_it_in_one_step() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for (at, text) in [(page.at(1, 1), "1"), (page.at(2, 2), "=20+22"), (page.at(2, 3), "5")] {
        session.select_cell(at);
        page.settle();
        session.edit_text(text.into());
        session.commit_edit();
        page.settle();
    }
    session.select_cell(page.at(1, 1));
    page.settle();

    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![Area(page.at(1, 1), page.at(2, 2))],
    });
    assert!(page.press("Delete", Focus::Stage));
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(2, 3)), "5");

    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(1, 1)), "1");
    assert_eq!(page.shown(page.at(2, 2)), "42");
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn classic_commit_keys_walk_inside_a_selection_and_wrap() {
    let page = Page::open();
    let session = page.session;
    assert!(page.press("Shift+ArrowDown", Focus::Stage));
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    let selection = session.selection().unwrap().target;
    assert!(page.press("4", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, selection);
    assert!(page.press("Tab", Focus::Editor));
    assert_eq!(session.active(), Some(page.at(1, 2)));
    assert_eq!(page.shown(page.at(1, 1)), "4");
    assert!(page.press("5", Focus::Stage));
    assert!(page.press("Enter", Focus::Editor));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert_eq!(page.shown(page.at(1, 2)), "5");
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(1, 1)));
    assert!(page.press("Shift+Enter", Focus::Stage));
    assert_eq!(session.active(), Some(page.at(2, 2)));
    assert_eq!(session.selection().unwrap().target, selection);
}

/// Native-only: drives Classic's Ctrl+Enter through the workbook host and undo history.
#[test]
fn classic_ctrl_enter_rebases_and_fills_disjoint_selection_in_one_edit() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for (row, value) in [(1, "7"), (2, "5")] {
        session.begin_edit(page.at(row, 1), Some(value.into()));
        session.commit_edit();
        page.settle();
    }
    let active = page.at(1, 2);
    let areas = vec![Area(active, page.at(2, 2)), Area(page.at(1, 4), page.at(2, 4))];
    let target = SourceRef::Cells { sheet: page.sheet, areas };
    session.select(Selection {
        seq: 0,
        target: target.clone(),
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    session.edit_text("=A1+$A$1".into());
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+Enter", Focus::Editor));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.selection().unwrap().target, target);
    assert!(session.edit().is_none());
    assert_eq!(page.shown(page.at(1, 2)), "14");
    assert_eq!(page.shown(page.at(2, 2)), "12");
    assert_eq!(page.shown(page.at(1, 4)), "7");
    assert_eq!(page.shown(page.at(2, 4)), "7");
    assert_eq!(page.shown(page.at(2, 3)), "");
    assert!(page.press("Ctrl+z", Focus::Stage));
    for (row, column) in [(1, 2), (2, 2), (1, 4), (2, 4)] {
        assert_eq!(page.shown(page.at(row, column)), "");
    }
}

/// Native-only: drives Copy Value from Above through the same workbook packets as Classic.
#[test]
fn classic_copy_value_above_preserves_number_bits_and_formula_like_text() {
    use calc_host::CellInput;

    let page = Page::open();
    let session = page.session;
    let above = page.at(2, 2);
    let target = page.at(3, 2);
    for (formula, display) in [("=1/3", "0.3333333333333333"), ("=\"=A1\"", "=A1")] {
        session.begin_edit(above, Some(formula.into()));
        session.commit_edit();
        page.settle();
        let before = session.stamp().unwrap().model;
        session.select_cell(target);
        page.settle();
        assert!(page.press("Ctrl+Shift+\"", Focus::Stage));
        let draft = session.edit().expect("the value entered the cell draft");
        assert_eq!((draft.mode, draft.at, draft.text.as_str()), (InputMode::Edit, target, display));
        assert_eq!(session.stamp().unwrap().model, before);
        assert!(page.shown(target).is_empty());
        assert!(page.press("Enter", Focus::Editor));
        assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
        page.host.with_session(SelectionCause::History, |book| {
            let cell = book.host().model().cell(target.cell().unwrap()).unwrap();
            match cell {
                CellInput::Number(number) if formula == "=1/3" => {
                    assert_eq!(number.to_bits(), (1.0f64 / 3.0).to_bits());
                }
                CellInput::Text(text) if formula == "=\"=A1\"" => {
                    assert_eq!(text.text().to_string_lossy(), "=A1");
                }
                other => panic!("unexpected literal for {formula}: {other:?}"),
            }
        });
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert!(page.shown(target).is_empty());
    }
}

/// Native-only: the workbook service has a clock of the test.
#[test]
fn todays_date_and_the_time_are_typed_and_read_back() {
    let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
    let page = Page::from_workbook(HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), options).unwrap());
    let session = page.session;
    use calc_skin::{WorkbookPort as _, query::Query as _};
    page.host.set_wall_clock(|| Some(46_023.0 + (14.0 * 60.0 + 7.0) / 1_440.0));
    let at = session.active().unwrap();
    for (keys, typed, held) in [("Ctrl+;", "1/1/2026", 46_023.0), ("Ctrl+Shift+:", "2:07 PM", (14.0 * 60.0 + 7.0) / 1_440.0)] {
        // Keys right after it go into the same entry.
        assert!(page.send(keys, Focus::Stage));
        page.settle();
        assert_eq!(session.edit().expect("an entry").text, typed);
        assert!(page.press("Enter", Focus::Editor));
        let cells = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
        let got = query::Cells::decode(page.port.ask(cells.request(), page::BUDGET).unwrap()).unwrap().body.cells[0].shown.value.clone();
        assert!(matches!(got, calc_skin::RawValue::Number { bits } if (f64::from_bits(bits) - held).abs() < 1e-12), "{got:?}");
        session.select_cell(at);
        page.settle();
    }
    session.begin_edit(at, Some("Made ".into()));
    assert!(page.press("Ctrl+;", Focus::Editor));
    assert_eq!(session.edit().unwrap().text, "Made 1/1/2026");
}

/// Native-only: holds back the workbook's packets while the keys are pressed.
#[test]
fn copy_from_above_right_after_an_entry_copies_that_entry() {
    for keys in ["Ctrl+'", "Ctrl+Shift+\""] {
        let page = Page::open();
        let session = page.session;
        let at = session.active().unwrap();
        session.begin_edit(at, Some("12".into()));
        assert!(page.send("Enter", Focus::Editor));
        assert!(page.send(keys, Focus::Stage));
        page.settle();
        let draft = session.edit().expect("a copy of the entry above");
        assert_eq!((draft.at, draft.text.as_str()), (page.at(at.2 + 1, at.3), "12"));
    }
}

/// Native-only: drives Classic's Ctrl+Shift+Enter through the workbook carrier and authored model.
#[test]
fn classic_ctrl_shift_enter_authors_one_fixed_legacy_array() {
    use calc_host::{ArrayKind, CellInput, FormulaForm};
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let active = page.at(1, 2);
    let last = page.at(2, 2);
    let target = SourceRef::Cells { sheet: page.sheet, areas: vec![Area(active, last)] };
    session.select(Selection {
        seq: 0,
        target: target.clone(),
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    session.edit_text("=SEQUENCE(3)".into());
    assert_eq!(session.stamp().unwrap().model.0, 0);
    assert!(page.press("Ctrl+Shift+Enter", Focus::Editor));
    assert_eq!(session.stamp().unwrap().model.0, 1);
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.selection().unwrap().target, target);
    assert!(session.edit().is_none());
    assert_eq!(page.shown(active), "1");
    assert_eq!(page.shown(last), "2");
    assert_eq!(page.shown(page.at(3, 2)), "");
    let fixed_array = |book: &HostSession| {
        let sheet = book.host().sheets()[0].id();
        let at = |key: Key| calc_host::value::CellKey::new(sheet, key.2, key.3).unwrap();
        let (anchor, member) = (at(active), at(last));
        let model = book.host().model();
        let array = model.definitions().array_containing(member).unwrap();
        assert_eq!(array.kind(), ArrayKind::Legacy);
        assert_eq!((array.area().first(), array.area().last()), (anchor, member));
        let Some(CellInput::Formula(formula)) = model.cell(anchor) else {
            panic!("the array anchor holds the formula")
        };
        assert_eq!(formula.form(), FormulaForm::Dynamic);
        assert!(model.cell(member).is_none());
    };
    let bytes = page.host.with_session(SelectionCause::History, |book| {
        fixed_array(book);
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let reopened = HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    fixed_array(&reopened);

    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, 2);
    assert_eq!(page.shown(active), "");
    assert_eq!(page.shown(last), "");
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn classic_enter_returns_to_the_start_column_of_a_tab_run() {
    let page = Page::open();
    assert!(page.press("1", Focus::Stage));
    assert!(page.press("Tab", Focus::Editor));
    assert_eq!(page.session.active(), Some(page.at(1, 2)));
    assert!(page.press("2", Focus::Stage));
    assert!(page.press("Tab", Focus::Editor));
    assert_eq!(page.session.active(), Some(page.at(1, 3)));
    assert!(page.press("3", Focus::Stage));
    assert!(page.press("Enter", Focus::Editor));
    assert_eq!(page.session.active(), Some(page.at(2, 1)));
    assert_eq!(page.shown(page.at(1, 1)), "1");
    assert_eq!(page.shown(page.at(1, 2)), "2");
    assert_eq!(page.shown(page.at(1, 3)), "3");
}

/// Native-only: links calc-host and calc-engine, which the page packages do not build for the browser tests.
#[test]
fn a_command_that_cannot_run_now_says_so_on_the_strip() {
    let page = Page::open();
    let session = page.session;
    assert!(page.press("x", Focus::Stage));
    assert!(matches!(
        session.command("edit.undo"),
        Err(CommandError::NotNow(_))
    ));
    assert_eq!(session.notice(), "Undo is not available now.");
    assert!(matches!(
        session.command("no.such"),
        Err(CommandError::Unknown(_))
    ));
    // The draft is untouched by either refusal.
    assert_eq!(session.edit().map(|draft| draft.text), Some("x".into()));
}

/// Native-only: links calc-host and calc-engine, which the page packages do not build for the browser tests.
#[test]
fn a_reader_runs_again_only_for_what_it_read() {
    let page = Page::open();
    let session = page.session;
    let runs = Arc::new(AtomicU32::new(0));
    let active = Memo::new({
        let runs = runs.clone();
        move |_| {
            runs.fetch_add(1, Ordering::Relaxed);
            session.active()
        }
    });
    assert_eq!(active.get_untracked(), Some(page.at(1, 1)));
    // Typing, committing and the frames that follow do not move the selection.
    page.press("7", Focus::Stage);
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "7");
    assert_eq!(active.get_untracked(), Some(page.at(1, 1)));
    assert_eq!(runs.load(Ordering::Relaxed), 1);
    page.press("ArrowDown", Focus::Stage);
    assert_eq!(active.get_untracked(), Some(page.at(2, 1)));
    assert!(runs.load(Ordering::Relaxed) > 1);
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn inspector_and_dock_switch_without_changing_the_workbook() {
    let page = Page::open();
    let session = page.session;
    // Inspector is a panel only: it opens beside the grid, and no view of that name is offered.
    assert!(session.offers_command("inspector.dock") && session.command("inspector.enlarge").is_err());
    // Its key opens and closes the panel, and the grid stays the view.
    let open = || leptos::prelude::untrack(|| dna_kit::dock::placed(session, "inspector.trace").is_some());
    assert!(page.press("Alt+Shift+I", Focus::Stage) && open() && session.view().0 == "classic");
    assert!(page.press("Alt+Shift+I", Focus::Stage) && !open());
    page.offer_inspector_view();
    let stamp = session.stamp();
    let selection = session.selection();

    session.command("inspector.dock").unwrap();
    assert_eq!(session.view().0, "classic");
    session.command("inspector.enlarge").unwrap();
    assert_eq!(session.view().0, "inspector");
    session.command("inspector.dependents").unwrap();
    session.command("view.classic").unwrap();
    page.settle();
    assert_eq!(session.selection(), selection);
    assert_eq!(session.stamp(), stamp);
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn explorer_trial_has_the_exact_caller_inputs_including_blanks() {
    use calc_skin::{FormulaAnswer, FormulaPort, FormulaQuery, Provenance, RawValue, TrialValue};

    let page = Page::open();
    let session = page.session;
    for (at, text) in [(page.at(1, 1), "42"), (page.at(3, 1), "=SUM(A1:A2)")] {
        session.select_cell(at);
        page.settle();
        session.edit_text(text.into());
        session.commit_edit();
        page.settle();
    }
    let watch = session.watch(query::TrialFor { at: page.at(3, 1) });
    page.settle();
    let Live::Ready(answer) = session.read(watch) else {
        panic!("The workbook did not serve a caller trial");
    };
    assert_eq!(answer.body.formula, "=SUM(A1:A2)");
    let caller = answer.body.caller.as_ref().unwrap();
    assert_eq!(caller.stamp, session.stamp().unwrap());
    assert_eq!(caller.at, page.at(3, 1));
    assert_eq!(caller.sheets.len(), 1);
    assert_eq!(caller.precedents.len(), 2);
    assert_eq!(caller.precedents[0].at, page.at(1, 1));
    assert_eq!(caller.precedents[0].shown.value, RawValue::Number { bits: 42_f64.to_bits() });
    assert_eq!(caller.precedents[0].shown.provenance, Provenance::Literal);
    assert_eq!(caller.precedents[1].at, page.at(2, 1));
    assert_eq!(caller.precedents[1].shown.value, RawValue::Blank);
    assert_eq!(caller.precedents[1].shown.provenance, Provenance::Empty);
    assert_eq!(session.active(), Some(caller.at));
    let stamp = caller.stamp;
    let result = Rc::new(RefCell::new(None));
    session.ask(FormulaQuery::Evaluate(answer.body), Box::new({
        let result = result.clone();
        move |answer| *result.borrow_mut() = Some(answer)
    }));
    page.settle();
    let Some(Ok(FormulaAnswer::Evaluated(shown))) = result.take() else {
        panic!("The session did not return the trial result");
    };
    let TrialValue::Scalar(cell) = shown.value else {
        panic!("Expected one result cell");
    };
    assert_eq!(cell.raw, RawValue::Number { bits: 42_f64.to_bits() });
    assert_eq!(session.stamp(), Some(stamp));
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn inspector_audits_large_ranges_and_previews_a_single_cell_repair() {
    use calc_skin::{Budget, Evidence};
    use dna_kit::commands::CommandId;
    let page = Page::open();
    let session = page.session;
    let at = page.at(1, 1);
    session.edit_text(r#"=SUMIFS(B1:B5000,C1:C5000,"West")"#.into());
    session.commit_edit();
    page.settle();

    let watch = session.following_with_budget::<query::ContributionsAt>(Budget {
        cells: 20_000,
        nodes: 4096,
        edges: 4096,
        bytes: 1_000_000,
        millis: 2000,
    });
    let query = query::ContributionsAt { at };
    watch.at(Some(query.clone()));
    page.settle();
    assert!(matches!(watch.at(Some(query)), Live::Ready(answer)
        if matches!(&answer.body, Evidence::Derived { body, .. } if body.inspected == 5000)));

    let before = session.stamp().unwrap();
    let original = session.entry();
    let replacement = r#"=SUMIFS(B1:B5000,C1:C5000,"West",D1:D5000,"Paid")"#;
    session
        .run(&dna_kit::Invocation {
            command: CommandId::new("inspector.repair"),
            args: serde_json::json!([at, original, replacement, before]),
        })
        .unwrap();
    page.settle();
    let Seam::Review(preview) = session.seam() else {
        panic!("expected explicit review")
    };
    assert_eq!(preview.writes.len(), 1);
    assert_eq!(preview.writes[0].at, at);
    assert_eq!(preview.writes[0].before.as_deref(), Some(original.as_str()));
    assert_eq!(preview.writes[0].after.as_deref(), Some(replacement));
    assert_eq!(session.entry(), original);
    assert_eq!(session.stamp(), Some(before));
    session.command("edit.cancel").unwrap();
    assert_eq!(session.seam(), Seam::Idle);
    session
        .run(&dna_kit::Invocation {
            command: CommandId::new("inspector.repair"),
            args: serde_json::json!([at, original, replacement, before]),
        })
        .unwrap();
    page.settle();
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(session.entry(), replacement);
    assert!(session.stamp().unwrap().model > before.model);
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn inspector_run_repair_translates_matching_siblings_and_undoes_once() {
    use calc_skin::grid::Area;
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    for row in 1..=5 {
        session.select_cell(page.at(row, 2));
        page.settle();
        let text = if row == 3 { "=99".into() } else { format!("=A{row}+2") };
        session.edit_text(text);
        session.commit_edit();
        page.settle();
    }
    let at = page.at(2, 2);
    session.select_cell(at);
    page.settle();
    let before = session.stamp().unwrap();
    let extent = Area(page.at(1, 2), page.at(5, 2));
    session
        .run(&dna_kit::Invocation {
            command: CommandId::new("inspector.repair-run"),
            args: serde_json::json!([at, "=A2+2", "=A2+$C$1+3", before, extent]),
        })
        .unwrap();
    page.settle();

    let Seam::Review(preview) = session.seam() else {
        panic!("a repair of matching siblings requires explicit review");
    };
    let writes: Vec<_> = preview
        .writes
        .iter()
        .map(|write| (write.at, write.after.as_deref().unwrap()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (page.at(1, 2), "=A1+$C$1+3"),
            (at, "=A2+$C$1+3"),
            (page.at(4, 2), "=A4+$C$1+3"),
            (page.at(5, 2), "=A5+$C$1+3"),
        ]
    );
    assert_eq!(session.stamp(), Some(before));
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(1, 2)), "3");
    assert_eq!(page.shown(page.at(3, 2)), "99");
    assert_eq!(page.shown(page.at(5, 2)), "3");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(1, 2)), "2");
    assert_eq!(page.shown(page.at(5, 2)), "2");
}

/// Native-only: drives the real workbook host through packets.
#[test]
fn inspector_finding_uses_presentation_history_and_undo() {
    let page = Page::open();
    let session = page.session;
    let before = session.stamp().unwrap();
    let text = "Check the Revenue.Window definition";
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("inspector.note-put"),
            args: serde_json::json!([page.at(1, 1), before, null, null, text]),
        })
        .unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before.model);
    assert!(session.stamp().unwrap().view > before.view);
    let notes = session.watch(query::NotesOf { anchor: None });
    page.settle();
    assert!(
        matches!(session.read(notes), Live::Ready(answer) if answer.body.len() == 1
        && answer.body[0].text == text && answer.body[0].source.as_ref() == Some(&session.selection().unwrap().target))
    );
    session.command("edit.undo").unwrap();
    page.settle();
    assert!(matches!(session.read(notes), Live::Ready(answer) if answer.body.is_empty()));
}

/// Native-only: drives the real workbook service by packets.
#[test]
fn notebook_linking_and_reordering_only_edit_the_view_part() {
    let page = Page::open();
    let session = page.session;
    let a1 = page.at(1, 1);
    let b1 = page.at(1, 2);
    session.edit_text("=21*2".into());
    session.commit_edit();
    page.settle();

    let before = session.stamp().unwrap();
    session.command("view.notebook").unwrap();
    page.settle();
    assert_eq!(session.stamp(), Some(before));
    assert_eq!(session.mode(), InputMode::NotebookCommand);

    session.command("notebook.link").unwrap();
    page.settle();
    let linked = session.stamp().unwrap();
    assert_eq!(linked.model, before.model);
    assert!(linked.view > before.view);

    session.select_cell(b1);
    page.settle();
    session.command("notebook.link").unwrap();
    page.settle();
    assert!(page.press("Alt+ArrowUp", Focus::Stage));
    assert!(page.press("Alt+p", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before.model);
    assert_eq!(page.shown(a1), "42");
    assert!(page.press("ArrowDown", Focus::Stage));
    assert_eq!(session.active(), Some(a1));
    assert!(page.press("d", Focus::Stage));
    assert!(page.press("d", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, before.model);
    assert_eq!(page.shown(a1), "42", "unlinking preserves the referenced worksheet cell");
}

/// Native-only: drives the real workbook service by packets.
#[test]
fn dc_n5u9c__a_lone_formula_and_its_inputs_start_a_notebook_both_ways() {
    for command in ["notebook.draft", "notebook.link"] {
        let page = Page::open();
        let session = page.session;
        for (row, text) in [(1, "1"), (2, "2"), (3, "=A1+A2")] {
            session.begin_edit(page.at(row, 1), Some(text.into()));
            session.commit_edit();
            page.settle();
        }
        session.select_cell(page.at(3, 1));
        session.command("view.notebook").unwrap();
        page.settle();
        let before = session.stamp().unwrap();
        let part = session.watch(query::ViewPartOf);
        let places = || {
            page.settle();
            let Live::Ready(answer) = session.read(part) else { panic!("the view part is read") };
            let Some(document) = answer.body.documents.iter().find(|doc| doc.view.0 == dna_view_notebook::ID) else {
                return Vec::new();
            };
            let cells = document.body["cells"].as_array().unwrap();
            cells
                .iter()
                .map(|item| {
                    let anchor = answer.body.anchors.iter().find(|anchor| item["id"] == serde_json::json!(anchor.id));
                    anchor.unwrap().area.unwrap().0
                })
                .collect::<Vec<_>>()
        };
        session.command(command).unwrap();
        page.settle();
        if command == "notebook.draft" {
            assert_eq!(session.stamp(), Some(before), "a draft changes nothing");
            session.command("notebook.keep").unwrap();
        }
        let expected = [page.at(1, 1), page.at(2, 1), page.at(3, 1)];
        assert_eq!(places(), expected, "{command}");
        assert_eq!(session.stamp().unwrap().model, before.model);

        // Linking what is there already adds nothing.
        session.select_cell(page.at(3, 1));
        session.command("notebook.link").unwrap();
        assert_eq!(places(), expected);

        session.begin_edit(page.at(3, 1), Some("=A1*A2+40".into()));
        session.commit_edit();
        page.settle();
        assert_eq!(page.shown(page.at(3, 1)), "42");
        session.command("edit.undo").unwrap();
        assert_eq!(places(), expected);
        assert_eq!(page.shown(page.at(3, 1)), "3");
        session.command("edit.undo").unwrap();
        assert!(places().is_empty(), "one step back takes the whole Notebook away");
        session.command("edit.redo").unwrap();
        assert_eq!(places(), expected);
    }
}

/// Native-only: drives the real workbook service by packets.
#[test]
fn dc_n5u9c__an_empty_or_changed_workbook_keeps_no_draft() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.draft").unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    let _ = session.command("notebook.keep");
    page.settle();
    assert_eq!(session.stamp(), Some(before), "an empty draft is not kept");

    session.begin_edit(page.at(1, 1), Some("=6*7".into()));
    session.commit_edit();
    page.settle();
    let changed = session.stamp().unwrap();
    let _ = session.command("notebook.keep");
    page.settle();
    assert_eq!(session.stamp(), Some(changed), "the draft is read again first");
    session.command("notebook.keep").unwrap();
    page.settle();
    assert!(session.stamp().unwrap().view > changed.view);
}

/// Native-only: drives Notebook authoring, placement and undo through the workbook service.
#[test]
fn notebook_authors_scalar_and_array_anchors_in_one_history_step_each() {
    use calc_skin::SourceRef;
    use calc_skin::grid::Area;
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    let part = session.watch(query::ViewPartOf);
    let run = |command, args| {
        session
            .run(&dna_kit::Invocation {
                command: CommandId::new(command),
                args,
            })
            .unwrap();
        page.settle();
    };

    session.command("notebook.new-formula").unwrap();
    page.settle();
    assert_eq!(session.stamp(), Some(before), "offering a slot is read-only");
    run("notebook.author", serde_json::json!("=21*2"));
    let sheet = session.active().unwrap();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    assert_eq!(page.shown(at(2, 2)), "42");

    for formula in ["=SEQUENCE(3,1)", "=SEQUENCE(2,1)"] {
        session.command("notebook.new-formula").unwrap();
        page.settle();
        run("notebook.author-columns", serde_json::json!(2));
        run("notebook.author", serde_json::json!(formula));
    }
    assert_eq!(page.shown(at(12, 1)), "3");
    assert_eq!(page.shown(at(11, 4)), "2");
    let Live::Ready(authored) = session.read(part) else {
        panic!("Notebook view part");
    };
    // One for each formula, and one that marks their worksheet.
    assert_eq!(authored.body.anchors.len(), 4);
    assert!(authored.body.anchors.iter().any(|anchor| {
        anchor.source == Some(SourceRef::Spill { anchor: at(10, 1) })
            && anchor.area == Some(Area(at(10, 1), at(12, 1)))
    }));

    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(at(10, 4)), "");
    assert_eq!(page.shown(at(12, 1)), "3");
    let Live::Ready(undone) = session.read(part) else {
        panic!("Notebook view part after undo");
    };
    assert_eq!(undone.body.anchors.len(), 3);
}

/// Native-only: drives owned-cell deletion and undo through the workbook service.
#[test]
fn notebook_deletes_owned_spill_anchor_and_declaration_together() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    for (command, args) in [
        ("notebook.author-columns", serde_json::json!(2)),
        ("notebook.author", serde_json::json!("=SEQUENCE(3,1)")),
    ] {
        session
            .run(&dna_kit::Invocation {
                command: dna_kit::commands::CommandId::new(command),
                args,
            })
            .unwrap();
        page.settle();
    }
    let anchor = session.active().unwrap();
    let filled = Key(anchor.0, anchor.1, anchor.2 + 2, anchor.3);
    assert_eq!(page.shown(filled), "3");
    let part = session.watch(query::ViewPartOf);
    page.settle();

    assert!(page.press("d", Focus::Stage));
    assert!(page.press("d", Focus::Stage));
    assert_eq!(page.shown(anchor), "");
    assert_eq!(page.shown(filled), "");
    let Live::Ready(deleted) = session.read(part) else {
        panic!("Notebook view part after delete");
    };
    let marked: Vec<_> = deleted.body.anchors.iter().map(|anchor| anchor.id).collect();
    assert_eq!(marked.len(), 1, "the mark on the Notebook's worksheet stays");

    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(filled), "3");
    let Live::Ready(undone) = session.read(part) else {
        panic!("Notebook view part after undo");
    };
    let entry = undone.body.anchors.iter().map(|anchor| anchor.id).find(|id| !marked.contains(id)).unwrap();

    session.command("view.classic").unwrap();
    session.select_cell(page.at(1, 2));
    page.settle();
    session.edit_text("=Notebook!A10+1".into());
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(page.at(1, 2)), "2");
    session.command("view.notebook").unwrap();
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("notebook.focus"),
            args: serde_json::json!(entry),
        })
        .unwrap();
    page.settle();
    session.command("notebook.delete").unwrap();
    page.settle();
    let Seam::Review(preview) = session.seam() else {
        panic!(
            "Review required when another formula reads the cell: {:?}; {}",
            session.seam(),
            session.notice()
        );
    };
    assert_eq!(preview.writes.len(), 1);
    assert_eq!(preview.writes[0].at, anchor);
    assert_eq!(page.shown(filled), "3");
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(filled), "");
    assert_eq!(page.shown(page.at(1, 2)), "1");
}

/// Native-only: drives the first Notebook formula, structural undo and redo by packets.
#[test]
fn notebook_creates_its_hidden_sheet_only_when_the_first_formula_commits() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.blank").unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    assert_eq!(session.summary().unwrap().sheets.len(), 1);
    assert_eq!(before.model.0, 0);

    session.command("notebook.new-formula").unwrap();
    page.settle();
    assert_eq!(session.stamp(), Some(before));
    let author = |text| {
        session
            .run(&dna_kit::Invocation {
                command: dna_kit::commands::CommandId::new("notebook.author"),
                args: serde_json::json!(text),
            })
            .unwrap();
        page.settle();
    };
    author("=21*");
    assert_eq!(session.stamp(), Some(before));
    assert_eq!(session.summary().unwrap().sheets.len(), 1);

    author("=21*2");
    let summary = session.summary().unwrap();
    let own = summary.sheets.iter().find(|sheet| sheet.name == "Notebook").unwrap();
    assert!(!own.visible && own.worksheet);
    let value = Key(own.sheet.0, own.sheet.1, 2, 2);
    assert_eq!(page.shown(value), "42");
    assert_eq!(page.shown(page.at(2, 2)), "");
    let part = session.watch(query::ViewPartOf);
    page.settle();
    assert!(matches!(session.read(part), Live::Ready(answer) if answer.body.anchors.len() == 2));

    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(session.summary().unwrap().sheets.len(), 1);
    assert!(matches!(session.read(part), Live::Ready(answer) if answer.body.anchors.is_empty()));

    session.command("edit.redo").unwrap();
    page.settle();
    assert_eq!(session.summary().unwrap().sheets.len(), 2);
    assert_eq!(page.shown(value), "42");
    assert!(matches!(session.read(part), Live::Ready(answer) if answer.body.anchors.len() == 2));
}

/// Native-only: the Notebook's own worksheet is a sheet like any other, over the workbook service.
#[test]
fn notebook_breaks_when_its_sheet_is_deleted_and_types_its_formula_again() {
    use dna_kit::dialog::sheet_uses;

    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    let add = |text: &str| {
        session.command("notebook.new-formula").unwrap();
        page.settle();
        run("notebook.author", serde_json::json!(text));
    };
    let sheets = || session.summary().unwrap().sheets.iter()
        .map(|sheet| format!("{}{}", sheet.name, if sheet.visible { "" } else { "~" })).collect::<Vec<_>>().join("|");
    let first = page.at(1, 1);
    let person = calc_skin::grid::Sheet(first.0, first.1);
    session.select_cell(first);
    session.edit_text("7".into());
    session.commit_edit();
    page.settle();
    session.command("view.notebook").unwrap();
    page.settle();
    add("Cost = 4 * 850");
    let cost = session.active().unwrap();
    add("Twice = Cost * 2");
    add("Seven = Sheet1!A1");
    let seven = session.active().unwrap();
    let own = calc_skin::grid::Sheet(cost.0, cost.1);
    assert_eq!((sheets().as_str(), page.shown(seven).as_str()), ("Sheet1|Notebook~", "7"));

    // The question before a delete counts the entries on the sheet, and the formulas that read it.
    let uses = |sheet| {
        let _ = sheet_uses(session, sheet);
        page.settle();
        sheet_uses(session, sheet)
    };
    assert_eq!(uses(person), ["1 Notebook entry uses this sheet. Its reference to it will break."]);
    assert_eq!(uses(own), ["3 Notebook entries use this sheet. Their references to it will break."]);

    // Classic opens on the person's sheet, not on the hidden one.
    session.command("view.classic").unwrap();
    page.settle();
    assert_eq!(session.active_sheet(), Some(person));
    session.command("view.notebook").unwrap();
    page.settle();
    run("notebook.show-sheet", serde_json::json!(true));
    assert_eq!(sheets(), "Sheet1|Notebook");
    run("notebook.show-sheet", serde_json::Value::Null);
    assert_eq!(sheets(), "Sheet1|Notebook~");
    let part = session.watch(query::ViewPartOf);
    page.settle();
    let Live::Ready(facts) = session.read(part) else { panic!("Notebook view part") };
    let entry = facts.body.anchors.iter().find(|anchor| anchor.area.is_some_and(|area| area.0 == cost)).unwrap().id;
    // Showing the cell in Classic shows its sheet.
    run("notebook.reveal", serde_json::json!(entry));
    assert_eq!(sheets(), "Sheet1|Notebook");
    assert_eq!((session.view().0.as_str(), session.active()), ("classic", Some(cost)));

    session.command("classic.delete-sheet").unwrap();
    page.settle();
    assert!(session.reviewed_deletion().is_some_and(|(sheet, _)| sheet == own));
    session.apply_review();
    page.settle();
    assert_eq!(sheets(), "Sheet1");

    // The entries stay. One is typed again and keeps its name.
    session.command("view.notebook").unwrap();
    page.settle();
    let kept = || {
        let Live::Ready(facts) = session.read(part) else { panic!("Notebook view part") };
        (facts.body.anchors.len(), facts.body.anchors.iter().filter(|anchor| anchor.source.is_some()).count())
    };
    assert_eq!(kept(), (4, 0));
    run("notebook.focus", serde_json::json!(entry));
    session.command("notebook.edit").unwrap();
    page.settle();
    run("notebook.author", serde_json::json!("=5*5"));
    assert_eq!(sheets(), "Sheet1|Notebook~", "{}", session.notice());
    assert_eq!(kept(), (4, 2));
    add("Again = Cost + 1");
    assert_eq!(page.shown(session.active().unwrap()), "26");
    assert_eq!(kept(), (5, 3));

    // A broken entry can be deleted, and its name with it.
    let Live::Ready(facts) = session.read(part) else { panic!("Notebook view part") };
    let broken = facts.body.anchors.iter().find(|anchor| anchor.source.is_none()).unwrap().id;
    run("notebook.focus", serde_json::json!(broken));
    session.command("notebook.delete").unwrap();
    page.settle();
    assert_eq!(kept(), (4, 3), "{}", session.notice());
}

/// Native-only: a person's sheet keeps its name and stays in sight, and the Notebook keeps to the sheet it made
/// when rows and columns of it are deleted. Drives the workbook service.
#[test]
fn notebook_leaves_a_persons_sheet_alone_and_keeps_to_its_own() {
    use calc_skin::{Batch, Change, ModelChange};

    let page = Page::open();
    let session = page.session;
    let change = |change| {
        let stamp = session.stamp().unwrap();
        session.submit(Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![],
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        });
        page.settle();
        if matches!(session.seam(), Seam::Review(_)) {
            session.apply_review();
            page.settle();
        }
        assert!(matches!(session.seam(), Seam::Idle), "{}", session.notice());
    };
    let first = page.at(1, 1);
    change(ModelChange::RenameSheet { sheet: calc_skin::grid::Sheet(first.0, first.1), name: "notebook".into() });
    session.command("view.notebook").unwrap();
    let add = |text: &str| {
        session.command("notebook.new-formula").unwrap();
        page.settle();
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("notebook.author"), args: serde_json::json!(text),
        }).unwrap();
        page.settle();
        session.active().unwrap()
    };
    let sheets = || session.summary().unwrap().sheets.into_iter().map(|entry| (entry.name, entry.visible)).collect::<Vec<_>>();
    let expected = [("notebook".to_owned(), true), ("Notebook (2)".to_owned(), false)];
    let made = add("=1+1");
    assert_eq!(sheets(), expected);
    let own = calc_skin::grid::Sheet(made.0, made.1);
    let corner = Key(own.0, own.1, 1, 1);
    let selected = calc_skin::grid::Area(corner, corner);
    change(ModelChange::InsertCells { selected, shift: calc_skin::InsertShift::EntireRow });
    change(ModelChange::InsertCells { selected, shift: calc_skin::InsertShift::EntireColumn });
    for _ in 0..2 {
        change(ModelChange::DeleteCells { selected, shift: calc_skin::DeleteShift::EntireRow });
    }
    change(ModelChange::DeleteCells { selected, shift: calc_skin::DeleteShift::EntireColumn });
    let next = add("=2+2");
    assert_eq!((sheets(), calc_skin::grid::Sheet(next.0, next.1)), (expected.to_vec(), own));
}

/// Native-only: names and callable LAMBDAs are read and invoked through the workbook service.
#[test]
fn notebook_names_a_spill_renames_its_callers_and_defines_a_lambda() {
    use calc_skin::{InventoryItem, InventoryKind, NameScope};
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    let names = session.watch(query::Inventory {
        kinds: vec![InventoryKind::Names],
    });
    let run = |command, args| {
        session
            .run(&dna_kit::Invocation {
                command: CommandId::new(command),
                args,
            })
            .unwrap();
        page.settle();
    };
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    run("notebook.author-columns", serde_json::json!(1));
    run("notebook.author", serde_json::json!("=SEQUENCE(2)"));
    let output = session.active().unwrap();
    run("notebook.name-output", serde_json::json!("scopeOrders"));

    let Live::Ready(created) = session.read(names) else {
        panic!("Workbook name inventory");
    };
    assert!(
        created.body.iter().any(|record| matches!(record, InventoryItem::Name { scope: NameScope::Workbook, name, formula, .. }
            if name == "scopeOrders" && formula == "=Notebook!$A$10#")),
        "Workbook names: {:?}; {}",
        created.body,
        session.notice()
    );
    session.command("view.classic").unwrap();
    session.select_cell(page.at(1, 1));
    page.settle();
    session.edit_text("=SUM(scopeOrders)".into());
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "3");

    session.command("view.notebook").unwrap();
    page.settle();
    run("notebook.name-output", serde_json::json!("filteredOrders"));
    assert_eq!(page.shown(output), "1");
    assert_eq!(page.shown(page.at(1, 1)), "3");
    session.select_cell(page.at(1, 1));
    page.settle();
    assert_eq!(session.entry(), "=SUM(filteredOrders)");
    session.command("edit.undo").unwrap();
    page.settle();
    session.select_cell(page.at(1, 1));
    page.settle();
    assert_eq!(session.entry(), "=SUM(scopeOrders)");

    session.command("notebook.delete").unwrap();
    page.settle();
    let Seam::Review(preview) = session.seam() else {
        panic!("Expected a review for removing the name read by SUM");
    };
    assert!(preview.properties.iter().any(|property| matches!(property,
        calc_skin::ModelPropertyDiff::DefinedName { before: Some(name), after: None, .. }
            if name.name == "scopeOrders")));
    assert_eq!(page.shown(output), "1");
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(output), "");
    assert_eq!(page.shown(page.at(1, 1)), "#NAME?");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(output), "1");
    assert_eq!(page.shown(page.at(1, 1)), "3");

    run(
        "notebook.author-lambda",
        serde_json::json!(["DoubleIt", "=LAMBDA(amount,amount*2)"]),
    );
    let Live::Ready(callable) = session.read(names) else {
        panic!("Workbook name inventory");
    };
    assert!(callable.body.iter().any(|record| matches!(record, InventoryItem::Name { scope: NameScope::Workbook, name, formula, .. }
        if name == "DoubleIt" && formula.contains("LAMBDA"))));
    session.command("view.classic").unwrap();
    session.select_cell(page.at(1, 2));
    page.settle();
    session.edit_text("=DoubleIt(21)".into());
    session.commit_edit();
    page.settle();
    assert_eq!(page.shown(page.at(1, 2)), "42");
}

/// Native-only: a result keeps the name that Name Manager gave it, and leaves its old name to what has it now.
#[test]
fn notebook_result_goes_by_its_name_in_the_workbook() {
    use calc_skin::{NameChange, NameScope};

    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    let command = |name| {
        session.command(name).unwrap();
        page.settle();
    };
    let renamed = |changes: Vec<NameChange>| {
        command("view.classic");
        assert!(page.press("Ctrl+F3", Focus::Stage));
        for change in changes {
            run("classic.change-name", serde_json::json!((session.stamp().unwrap().model, NameScope::Workbook, change)));
        }
        assert!(page.press("Escape", Focus::ActionField));
    };
    let edit = |at: Key, text: &str| {
        command("view.notebook");
        session.select_cell(at);
        page.settle();
        assert!(page.press("Enter", Focus::Stage));
        assert_eq!(session.edit().unwrap().at, at);
        session.edit_text(text.into());
        assert!(page.press("Ctrl+Enter", Focus::Editor));
        page.settle();
        assert!(session.edit().is_none(), "{}", session.notice());
    };
    let rename = || NameChange::Rename { name: "Retail".into(), to: "RetailNew".into() };
    let reuse = || NameChange::Define { name: "Retail".into(), formula: "=99".into(), comment: None };

    let (a, b) = (page.at(1, 1), page.at(1, 2));
    let sums = || [page.shown(a), page.shown(b)];
    command("view.notebook");
    command("notebook.new-formula");
    run("notebook.author", serde_json::json!("Retail = 7*6"));
    let first = session.active().unwrap();
    assert_eq!(page.shown(first), "42");
    let stamp = session.stamp().unwrap();
    session.submit(calc_skin::Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: None,
        changes: vec![calc_skin::Change::Model(calc_skin::ModelChange::RenameSheet {
            sheet: calc_skin::grid::Sheet(first.0, first.1), name: "Bob's shop".into(),
        })],
    });
    page.settle();
    renamed(vec![rename(), reuse()]);
    for (at, text) in [(a, "=SUM(Retail)"), (b, "=SUM(RetailNew)")] {
        session.select_cell(at);
        page.settle();
        session.edit_text(text.into());
        session.commit_edit();
        page.settle();
    }
    assert_eq!(sums(), ["99", "42"]);

    // In place, to another place, and back to one value.
    for (text, sum) in [("=7*8", "56"), ("=SEQUENCE(2)", "3"), ("=7*9", "63")] {
        let at = if text == "=7*9" { Key(first.0, first.1, 10, 1) } else { first };
        edit(at, text);
        assert_eq!(sums(), ["99", sum], "{text}");
        command("edit.undo");
        command("edit.redo");
        assert_eq!(sums(), ["99", sum], "{text} after Undo and Redo");
    }

    // A name typed in the Notebook goes to the result, and so does the removal of its name.
    command("view.notebook");
    run("notebook.name-output", serde_json::json!("Shop"));
    assert_eq!(sums(), ["99", "63"]);
    session.select_cell(b);
    page.settle();
    assert_eq!(session.entry(), "=SUM(Shop)");
    renamed(vec![NameChange::Rename { name: "Shop".into(), to: "Store".into() },
        NameChange::Define { name: "Shop".into(), formula: "=7".into(), comment: None }]);
    session.select_cell(a);
    page.settle();
    session.edit_text("=SUM(Shop)".into());
    session.commit_edit();
    page.settle();
    command("view.notebook");
    command("notebook.delete");
    if matches!(session.seam(), Seam::Review(_)) {
        command("edit.apply-review");
    }
    assert_eq!(sums(), ["7", "#NAME?"]);
    command("edit.undo");
    assert_eq!(sums(), ["7", "63"]);
}

/// Native-only: the cell of a function takes its name away with it, but not one that has become something else.
#[test]
fn notebook_function_leaves_a_name_that_is_no_longer_its_own() {
    use calc_skin::{NameChange, NameScope};

    for (reused, left) in [(None, "#NAME?"), (Some("=99"), "100"), (Some("=LAMBDA(x,x*3)"), "43")] {
        let page = Page::open();
        let session = page.session;
        let run = |command, args| {
            session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
            page.settle();
        };
        session.command("view.notebook").unwrap();
        page.settle();
        run("notebook.author-lambda", serde_json::json!(("DoubleIt", "= lambda(x, x * 2)")));
        session.command("view.classic").unwrap();
        page.settle();
        if let Some(formula) = reused {
            assert!(page.press("Ctrl+F3", Focus::Stage));
            for change in [
                NameChange::Rename { name: "DoubleIt".into(), to: "Twice".into() },
                NameChange::Define { name: "DoubleIt".into(), formula: formula.into(), comment: None },
            ] {
                run("classic.change-name", serde_json::json!((session.stamp().unwrap().model, NameScope::Workbook, change)));
            }
            assert!(page.press("Escape", Focus::ActionField));
        }
        let call = if reused == Some("=99") { "=DoubleIt+1" } else { "=DoubleIt(14)+1" };
        for (at, text) in [(page.at(1, 1), call), (page.at(1, 2), "=Twice(21)")] {
            session.select_cell(at);
            page.settle();
            session.edit_text(text.into());
            session.commit_edit();
            page.settle();
        }
        session.command("view.notebook").unwrap();
        page.settle();
        session.command("notebook.delete").unwrap();
        page.settle();
        if matches!(session.seam(), Seam::Review(_)) {
            session.command("edit.apply-review").unwrap();
            page.settle();
        }
        assert_eq!(page.shown(page.at(1, 1)), left, "{reused:?}");
        assert_eq!(page.shown(page.at(1, 2)), if reused.is_some() { "42" } else { "#NAME?" });
    }
}

/// Native-only: exercises a named spill obstruction through the preview and undo route.
#[test]
fn notebook_preview_moves_a_named_spill_obstruction_without_overwriting() {
    use calc_skin::{Batch, Change, InventoryItem, InventoryKind, ModelChange, NameChange, NameScope};
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: CommandId::new(command), args }).unwrap();
        page.settle();
    };
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    run("notebook.author-columns", serde_json::json!(1));
    run("notebook.author", serde_json::json!("=SEQUENCE(MAX(1,B2))"));
    let anchor = session.active().unwrap();
    let at = |row, col| Key(anchor.0, anchor.1, row, col);
    assert_eq!(page.shown(anchor), "1");
    let obstruction = at(12, 1);
    let target = at(10, 25);
    let enter = |at, formula: &str| {
        session.select_cell(at);
        page.settle();
        session.edit_text(formula.into());
        session.commit_edit();
        page.settle();
    };
    session.command("view.classic").unwrap();
    enter(obstruction, r#"="Review with Sam""#);
    enter(target, "Reserved");
    let stamp = session.stamp().unwrap();
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some("Name review note".into()),
        changes: vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define {
                comment: None,
                name: "reviewNote".into(),
                formula: "=Notebook!$A$12".into(),
            },
        })],
    });
    page.settle();
    enter(at(2, 2), "4");
    assert_eq!(page.shown(anchor), "#SPILL!");
    let names = session.watch(query::Inventory { kinds: vec![InventoryKind::Names] });
    let has_note = |address: &str| {
        matches!(session.read(names), Live::Ready(answer) if answer.body.iter().any(|entry| matches!(
            entry, InventoryItem::Name { name, formula, .. } if name == "reviewNote" && formula.ends_with(address)
        )))
    };
    session.command("view.notebook").unwrap();
    page.settle();
    assert!(has_note("$A$12"));
    let blocked = session.stamp().unwrap();
    run("notebook.move-obstruction", serde_json::json!([anchor, obstruction, target]));
    assert_eq!(session.stamp(), Some(blocked));
    assert_eq!(page.shown(target), "Reserved");
    assert_eq!(page.shown(anchor), "#SPILL!");

    let vacant = at(12, 25);
    run("notebook.move-obstruction", serde_json::json!([anchor, obstruction, vacant]));
    let Seam::Review(preview) = session.seam() else {
        panic!("Expected a move review: {}", session.notice());
    };
    assert_eq!(preview.writes.len(), 2);
    assert_eq!(session.stamp(), Some(blocked));
    assert!(has_note("$A$12"));
    session.command("edit.cancel").unwrap();
    page.settle();
    assert!(matches!(session.seam(), Seam::Idle));
    assert_eq!(session.stamp(), Some(blocked));
    assert_eq!(page.shown(anchor), "#SPILL!");
    assert_eq!(page.shown(vacant), "");
    run("notebook.move-obstruction", serde_json::json!([anchor, obstruction, vacant]));
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(at(13, 1)), "4");
    assert_eq!(page.shown(vacant), "Review with Sam");
    assert!(has_note("$Y$12"));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(anchor), "#SPILL!");
    assert_eq!(page.shown(obstruction), "Review with Sam");
    assert!(has_note("$A$12"));
}

/// Native-only: a result that moves because its shape changed takes its label along, and no other cell. The cell to its left
/// need not be the label: a column can have been inserted, or the name given later (notebook-column of the reviewer's
/// findings).
#[test]
fn notebook_a_result_that_moves_clears_its_label_and_no_other_cell() {
    let run = |page: &Page, command, args| {
        page.session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    let write = |page: &Page, at: Key, text: &str| {
        page.session.select_cell(at);
        page.settle();
        page.session.begin_edit(at, Some(text.into()));
        page.session.commit_edit();
        page.settle();
    };
    // What is authored, the name given to it later, whether a column is inserted before it, what is then typed to its left,
    // and what stands there after the move.
    for (typed, name, inserted, left, stays) in [
        ("Quotes = 7*6", None, false, None, ""),
        ("Unit  price = 7*6", None, false, None, ""),
        ("Quotes = 7*6", None, true, Some("=17+8"), "25"),
        ("Quotes = 7*6", None, true, Some("Offers"), "Offers"),
        ("Quotes = 7*6", None, true, None, ""),
        ("=7*6", Some("Quotes"), false, Some("=17+8"), "25"),
        ("=7*6", Some("Quotes"), false, Some("Offers"), "Offers"),
        ("=7*6", None, false, Some("Quotes"), "Quotes"),
        // A formula that shows the name is no label either.
        ("=7*6", Some("Quotes"), false, Some("=\"Quo\"&\"tes\""), "Quotes"),
    ] {
        let case = format!("{typed}, {name:?}, {inserted}, {left:?}");
        let page = Page::open();
        let session = page.session;
        run(&page, "view.notebook", serde_json::Value::Null);
        run(&page, "notebook.new-formula", serde_json::Value::Null);
        run(&page, "notebook.author", serde_json::json!(typed));
        let mut at = session.active().unwrap();
        assert_eq!(page.shown(at), "42", "{case}");
        if let Some(name) = name {
            run(&page, "notebook.name-output", serde_json::json!(name));
        }
        run(&page, "notebook.show-sheet", serde_json::Value::Null);
        run(&page, "view.classic", serde_json::Value::Null);
        if inserted {
            session.select_cell(at);
            page.settle();
            run(&page, "classic.insert-columns", serde_json::Value::Null);
            at.3 += 1;
        }
        let beside = Key(at.0, at.1, at.2, at.3 - 1);
        if let Some(left) = left {
            write(&page, beside, left);
        }
        let before = page.shown(beside);
        run(&page, "view.notebook", serde_json::Value::Null);
        assert!(page.press("Enter", Focus::Stage));
        assert_eq!(session.edit().unwrap().at, at, "{case}");
        session.edit_text("=SEQUENCE(2)".into());
        assert!(page.press("Ctrl+Enter", Focus::Editor));
        page.settle();
        assert!(session.edit().is_none(), "{case}: {}", session.notice());
        assert_eq!([at, Key(at.0, at.1, 10, 1), Key(at.0, at.1, 11, 1)].map(|at| page.shown(at)), ["", "1", "2"], "{case}");
        assert_eq!(page.shown(beside), stays, "{case}");
        run(&page, "edit.undo", serde_json::Value::Null);
        assert_eq!([page.shown(beside), page.shown(at)], [before, "42".into()], "{case}: one Undo");
        run(&page, "edit.redo", serde_json::Value::Null);
        assert_eq!(page.shown(beside), stays, "{case}: Redo");
    }
}

/// Native-only: verifies a moved spill's name, backing anchor and Undo through the workbook packets.
#[test]
fn notebook_moving_a_lane_moves_the_spill_and_the_notebook_anchor() {
    use calc_skin::{InventoryItem, InventoryKind, SourceRef};
    use dna_kit::commands::CommandId;
    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: CommandId::new(command), args }).unwrap();
        page.settle();
    };
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    run("notebook.author-columns", serde_json::json!(2));
    run("notebook.author", serde_json::json!("=SEQUENCE(4,2)"));
    let anchor = session.active().unwrap();
    let at = |row, col| Key(anchor.0, anchor.1, row, col);
    let to = at(10, 4);
    run("notebook.name-output", serde_json::json!("scopeOrders"));
    let part = session.watch(query::ViewPartOf);
    let names = session.watch(query::Inventory { kinds: vec![InventoryKind::Names] });
    page.settle();
    run("notebook.move-lane", serde_json::json!([anchor, to]));
    assert!(matches!(session.seam(), Seam::Review(_)));
    assert_eq!(page.shown(at(13, 2)), "8");
    assert_eq!(page.shown(to), "");
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(anchor), "");
    assert_eq!(page.shown(at(13, 5)), "8");
    assert!(matches!(session.read(part), Live::Ready(answer) if answer.body.anchors.iter().any(|a|
        a.source == Some(SourceRef::Spill { anchor: to }))));
    assert!(matches!(session.read(names), Live::Ready(answer) if answer.body.iter().any(|record| matches!(record,
        InventoryItem::Name { name, formula, .. } if name == "scopeOrders" && formula.contains("$D$10")
    ))));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(at(13, 2)), "8");
    assert_eq!(page.shown(to), "");
    assert!(matches!(session.read(part), Live::Ready(answer) if answer.body.anchors.iter().any(|a|
        a.source == Some(SourceRef::Spill { anchor }))));
    assert!(matches!(session.read(names), Live::Ready(answer) if answer.body.iter().any(|record| matches!(record,
        InventoryItem::Name { name, formula, .. } if name == "scopeOrders" && formula.contains("$A$10")
    ))));
}

/// Native-only: drives Notebook insert, advance, and commit through the Session keymap.
#[test]
fn notebook_jupyter_inserts_code_slots_and_advances_after_a_successful_run() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.blank").unwrap();
    let part = session.watch(query::ViewPartOf);
    page.settle();
    let cells = || {
        let Live::Ready(snapshot) = session.read(part) else {
            panic!("Notebook declaration is unavailable");
        };
        snapshot.body.documents.into_iter()
            .find(|doc| doc.view.0 == dna_view_notebook::ID).unwrap()
            .body["cells"].as_array().unwrap().clone()
    };
    assert!(page.press("B", Focus::Stage));
    page.settle();
    assert_eq!(cells()[0]["kind"], "code-slot");
    let empty = session.stamp().unwrap();
    assert!(page.press("Enter", Focus::Stage));
    page.settle();
    let invoke = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args })
            .unwrap();
        page.settle();
    };
    invoke("notebook.author", serde_json::json!("=20+22"));
    let at = session.active().unwrap();
    assert_eq!(page.shown(at), "42");
    assert_eq!(cells().len(), 1);
    assert_eq!(cells()[0]["kind"], "formula");
    assert!(session.stamp().unwrap().model > empty.model);

    assert!(page.press("Enter", Focus::Stage));
    session.edit_text("=1+".into());
    assert!(page.press("Shift+Enter", Focus::Editor));
    assert_eq!(cells().len(), 1);
    assert!(session.edit().is_some());
    assert_eq!(page.shown(at), "42");
    session.edit_text("=6*7".into());
    assert!(page.press("Shift+Enter", Focus::Editor));
    page.settle();
    assert_eq!(page.shown(at), "42");
    // A new cell is open after the last one. Nothing is saved for it until something is typed.
    assert_eq!(cells().len(), 1);

    assert!(page.press("K", Focus::Stage));
    assert!(page.press("Enter", Focus::Stage));
    session.edit_text("=6*8".into());
    assert!(page.press("Alt+Enter", Focus::Editor));
    page.settle();
    assert_eq!(page.shown(at), "48");
    assert_eq!(cells().len(), 1, "an open cell is not saved before it runs");
    assert!(page.press("A", Focus::Stage));
    page.settle();
    assert_eq!(cells().len(), 2);
    assert_eq!((&cells()[0]["kind"], &cells()[1]["kind"]), (&"code-slot".into(), &"formula".into()));
    assert!(page.press("M", Focus::Stage));
    page.settle();
    assert_eq!(cells()[0]["kind"], "prose");
    assert!(page.press("Y", Focus::Stage));
    page.settle();
    assert_eq!(cells()[0]["kind"], "code-slot");
    assert!(page.press("B", Focus::Stage));
    page.settle();
    assert_eq!((cells().len(), &cells()[1]["kind"]), (3, &"code-slot".into()));
}

/// Native-only: cut and paste the real Notebook declaration and keep its workbook ownership.
#[test]
fn notebook_cut_and_paste_keeps_the_owned_cell_and_its_name() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args })
            .unwrap();
        page.settle();
    };
    run("notebook.author", serde_json::json!("=6*7"));
    let at = session.active().unwrap();
    run("notebook.name-output", serde_json::json!("reportTotal"));
    assert_eq!(page.shown(at), "42");
    let part = session.watch(query::ViewPartOf);
    page.settle();
    let cells = || {
        let Live::Ready(answer) = session.read(part) else {
            panic!("Notebook declaration is unavailable");
        };
        answer.body.documents.into_iter()
            .find(|doc| doc.view.0 == dna_view_notebook::ID).unwrap()
            .body["cells"].as_array().unwrap().clone()
    };
    let before = session.stamp().unwrap();
    assert_eq!(cells()[0]["owned"], true);
    assert!(page.press("X", Focus::Stage));
    assert!(cells().is_empty());
    assert_eq!(page.shown(at), "42");
    assert_eq!(session.stamp().unwrap().model, before.model);
    assert!(page.press("V", Focus::Stage));
    assert_eq!(cells().len(), 1);
    assert_eq!(cells()[0]["owned"], true);
    assert_eq!(cells()[0]["output_name"], "reportTotal");
    assert_eq!(session.stamp().unwrap().model, before.model);
    session.command("notebook.delete").unwrap();
    page.settle();
    assert!(cells().is_empty());
    assert_eq!(page.shown(at), "");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(at), "42");
    assert_eq!(cells()[0]["output_name"], "reportTotal");
}

/// Native-only: Undo brought a cut formula back, so what is pasted in another Notebook is a formula of its own.
#[test]
fn notebook_pastes_a_second_formula_after_the_cut_was_undone() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    run("notebook.author", serde_json::json!("Deposit = 7*350"));
    let deposit = session.active().unwrap();
    assert!(page.press("X", Focus::Stage));
    session.command("edit.undo").unwrap();
    page.settle();
    dna_view_notebook::NOTEBOOKS.add(session, None).unwrap();
    page.settle();
    run("notebook.new-formula", serde_json::json!(null));
    run("notebook.author", serde_json::json!("Freight = 9"));
    assert!(page.press("V", Focus::Stage));
    let pasted = session.active().unwrap();
    assert_ne!(pasted, deposit);
    assert_eq!((page.shown(pasted), page.shown(deposit)), ("2450".into(), "2450".into()));
    session.select_cell(pasted);
    page.settle();
    session.edit_text("=12*20".into());
    session.commit_edit();
    page.settle();
    assert_eq!((page.shown(pasted), page.shown(deposit)), ("240".into(), "2450".into()));
}

/// Native-only: the label beside a formula, the sentences that show its name, and the cells that a sentence shows follow
/// a new name of the result and of the worksheet.
#[test]
fn notebook_labels_and_sentences_follow_new_names() {
    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    let first = page.at(1, 1);
    session.select_cell(first);
    session.edit_text("100".into());
    session.commit_edit();
    page.settle();
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    run("notebook.author", serde_json::json!("East = 7*125.5"));
    let east = session.active().unwrap();
    let label = Key(east.0, east.1, east.2, east.3 - 1);
    assert_eq!(page.shown(label), "East");
    let part = session.watch(query::ViewPartOf);
    page.settle();
    let text = || {
        let Live::Ready(answer) = session.read(part) else { panic!("the Notebook's document") };
        let doc = answer.body.documents.iter().find(|doc| doc.view.0 == dna_view_notebook::ID).unwrap();
        let cell = doc.body["cells"].as_array().unwrap().iter().find(|cell| cell["kind"] == "prose").unwrap().clone();
        let links = cell["links"].as_array().cloned().unwrap_or_default();
        let anchors = links.iter().map(|link| {
            let id: calc_skin::AnchorId = serde_json::from_value(link["anchor"].clone()).unwrap();
            answer.body.anchors.iter().find(|anchor| anchor.id == id).and_then(|anchor| anchor.source.clone())
        }).collect::<Vec<_>>();
        (cell["id"].clone(), cell["markdown"].as_str().unwrap().to_owned(), anchors)
    };
    session.command("notebook.prose-below").unwrap();
    page.settle();
    run("notebook.save-prose", serde_json::json!([text().0, "We had {=Sheet1!A1} visits, {=east} due.", "Stay"]));
    let cells = calc_skin::SourceRef::Cells {
        sheet: calc_skin::grid::Sheet(first.0, first.1), areas: vec![calc_skin::grid::Area(first, first)],
    };
    assert_eq!(text().2, [Some(cells.clone())]);

    session.select_cell(east);
    page.settle();
    run("notebook.previous", serde_json::json!(null));
    run("notebook.name-output", serde_json::json!("West"));
    assert_eq!(page.shown(label), "West");
    assert_eq!(text().1, "We had {=Sheet1!A1} visits, {=West} due.");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(label), "East", "one step of Undo");

    // Another worksheet that takes the old name does not take over the sentence.
    for changes in [
        calc_skin::ModelChange::RenameSheet { sheet: calc_skin::grid::Sheet(first.0, first.1), name: "North visits".into() },
        calc_skin::ModelChange::RenameSheet { sheet: calc_skin::grid::Sheet(east.0, east.1), name: "Sheet1".into() },
    ] {
        let stamp = session.stamp().unwrap();
        session.submit(calc_skin::Batch {
            id: String::new(), workbook: Some(stamp.workbook), base: Some(stamp.model), expects: vec![],
            selection_seq: None, label: None, changes: vec![calc_skin::Change::Model(changes)],
        });
        page.settle();
    }
    assert_eq!(text().2, [Some(cells)]);
}

/// Native-only: the Alt+Enter command keeps multiline formula text in the draft.
#[test]
fn notebook_runs_a_formula_of_several_lines_with_alt_enter_and_leaves_enter_to_the_field() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("notebook.author"),
        args: serde_json::json!("=42"),
    }).unwrap();
    page.settle();
    let active = session.active().unwrap();
    let before = session.stamp().unwrap();
    assert!(page.press("Enter", Focus::Stage));
    let formula = "=LET(x,\n6,x*7)";
    session.edit_text(formula.into());
    // Enter is the field's own key and starts a line there, as in Jupyter.
    assert!(!page.press("Enter", Focus::Editor));
    assert_eq!((session.stamp(), session.edit().unwrap().text), (Some(before), formula.to_owned()));
    session.edit_text("=LET(x,\n6,x*8)".into());
    assert!(page.press("Alt+Enter", Focus::Editor));
    page.settle();
    assert!(session.edit().is_none());
    assert_eq!(page.shown(active), "48");
}

/// Native-only: F4 uses the shared formula-anchor cycle through the Notebook keymap.
#[test]
fn notebook_f4_cycles_the_current_formula_reference_without_running() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.new-formula").unwrap();
    page.settle();
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("notebook.author"),
        args: serde_json::json!("=42"),
    }).unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    assert!(page.press("Enter", Focus::Stage));
    session.edit_text("=B2".into());
    for reference in ["=$B$2", "=B$2", "=$B2", "=B2"] {
        assert!(page.press("F4", Focus::Editor));
        assert_eq!(session.edit().unwrap().text, reference);
    }
    assert_eq!(session.stamp(), Some(before));
}

/// Native-only: tests inline controls through the Notebook command table and workbook history.
#[test]
fn notebook_control_updates_the_formula_with_one_live_workbook_edit() {
    use calc_skin::query::ViewPartOf;
    let page = Page::open();
    let session = page.session;
    let input = page.at(3, 2);
    let result = page.at(2, 10);
    let enter = |at, text: &str| {
        session.select_cell(at);
        page.settle();
        session.edit_text(text.into());
        session.commit_edit();
        page.settle();
    };
    enter(input, "Pending");
    enter(result, r#"=IF(B3="Pending",3,5)"#);
    assert_eq!(page.shown(result), "3");
    session.command("view.notebook").unwrap();
    let part = session.watch(ViewPartOf);
    page.settle();
    let before = session.stamp().unwrap();
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    run("notebook.add-control", serde_json::json!(["Status", "Sheet1!B3", {
        "type": "choice", "options": ["Pending", "Paid"],
    }]));
    let linked = session.stamp().unwrap();
    assert_eq!(before.model, linked.model);
    assert!(before.view < linked.view);
    let Live::Ready(saved) = session.read(part) else { panic!("Notebook block not saved"); };
    let anchor = saved.body.anchors[0].id;
    run("notebook.set-control", serde_json::json!([anchor, "Paid"]));
    assert_eq!(page.shown(input), "Paid");
    assert_eq!(page.shown(result), "5");
    assert_eq!(session.stamp().unwrap().view, linked.view);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(input), "Pending");
    assert_eq!(page.shown(result), "3");
}

/// Native-only: verifies the block inserter shortcut belongs to Notebook command mode.
#[test]
fn notebook_block_inserter_uses_the_notebook_command_map() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    assert!(page.press("/", Focus::Stage));
    assert_eq!(session.stamp(), Some(before));
    assert!(page.press("/", Focus::Stage));
    assert_eq!(session.stamp(), Some(before));
}

/// Native-only: drives the real workbook service by packets.
#[test]
fn notebook_escape_holds_the_old_output_until_the_formula_runs() {
    let page = Page::open();
    let session = page.session;
    let a1 = page.at(1, 1);
    let before = session.stamp().unwrap();
    session.command("view.notebook").unwrap();
    session.command("notebook.link").unwrap();
    page.settle();

    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Edit);
    session.edit_text("=6*7".into());
    assert!(!page.press("Enter", Focus::Editor), "plain Enter belongs to the text editor");
    assert!(page.press("Escape", Focus::Editor));
    assert_eq!(session.mode(), InputMode::NotebookCommand);
    assert_eq!(session.held_edit(a1).unwrap().text, "=6*7");
    assert_eq!(page.shown(a1), "");
    assert_eq!(session.stamp().unwrap().model, before.model);
    assert!(!page.press("q", Focus::Stage));
    assert!(session.edit().is_none());

    session.command("view.classic").unwrap();
    page.settle();
    assert_eq!(session.held_edits(), 1);
    assert!(page.press("F2", Focus::Stage));
    assert_eq!(session.entry(), "");
    assert!(page.press("Escape", Focus::Editor));

    session.command("view.notebook").unwrap();
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(session.entry(), "=6*7");
    assert!(page.press("Ctrl+Enter", Focus::Editor));
    assert_eq!(page.shown(a1), "42");
    assert_eq!(session.held_edits(), 0);
    assert_eq!(session.mode(), InputMode::NotebookCommand);
}


/// Native-only: drives the real workbook service by packets.
#[test]
fn notebook_run_all_gives_each_draft_its_own_undo_step() {
    let page = Page::open();
    let session = page.session;
    let a1 = page.at(1, 1);
    let b1 = page.at(1, 2);
    session.command("view.notebook").unwrap();

    for (at, formula) in [(a1, "=20+1"), (b1, "=A1*2")] {
        session.select_cell(at);
        page.settle();
        session.command("notebook.link").unwrap();
        page.settle();
        assert!(page.press("Enter", Focus::Stage));
        session.edit_text(formula.into());
        assert!(page.press("Escape", Focus::Editor));
    }
    assert_eq!(session.held_edits(), 2);
    assert_eq!((page.shown(a1), page.shown(b1)), ("".into(), "".into()));

    session.command("notebook.run-all").unwrap();
    page.settle();
    assert_eq!(session.held_edits(), 0);
    assert_eq!((page.shown(a1), page.shown(b1)), ("21".into(), "42".into()));

    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!((page.shown(a1), page.shown(b1)), ("21".into(), "".into()));
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!((page.shown(a1), page.shown(b1)), ("".into(), "".into()));
}

/// Native-only: saves and reopens a notebook through the real workbook service.
#[test]
fn notebook_delete_prefix_does_not_carry_into_a_reopened_workbook() {
    let page = Page::open();
    let session = page.session;
    session.command("view.notebook").unwrap();
    session.command("notebook.link").unwrap();
    page.settle();
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
        let mut bytes = Vec::new();
        workbook
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        bytes
    });

    assert!(page.press("d", Focus::Stage));
    session.open("Reopened notebook.xlsx".into(), bytes);
    page.settle();
    let reopened = session.stamp().unwrap();
    assert_eq!(session.view().0, "classic");
    session.command("view.notebook").unwrap();

    assert!(page.press("d", Focus::Stage));
    assert_eq!(session.stamp().unwrap().view, reopened.view);
    assert!(page.press("d", Focus::Stage));
    assert!(session.stamp().unwrap().view > reopened.view);
}

/// Native-only: opens generated workbooks through the real workbook service.
#[test]
fn a_preferred_app_is_offered_and_never_opens_by_itself() {
    const APP: &str = r#"<decl id="00000000-0000-0000-0000-000000000001" view="app" schema="1"><![CDATA[{"schema":"dna.page/1","title":"Planner","root":{"kind":"Stack","children":[]}}]]></decl>"#;

    let page = Page::open();
    let session = page.session;
    let open = |prefs: &str, docs: &str| {
        let ns = "urn:dnacalc:views:v1";
        let bytes = calc_doc::write_session(&calc_doc::SessionFile {
            sheet: "Loan".into(),
            formula: None,
            constants: Vec::new(),
            custom: Some(calc_doc::CustomXmlItem {
                namespace: ns.into(),
                content: format!(r#"<dnaViews xmlns="{ns}" version="1">{prefs}<decls>{docs}</decls></dnaViews>"#)
                    .into_bytes(),
            }),
            date_1904: false,
            cached: None,
            vba: None,
            look: None,
        }).unwrap();
        session.open("Planner.xlsx".into(), bytes);
        page.settle();
    };

    open("", APP);
    let Live::Ready(part) = session.view_part() else {
        panic!("the authored App declaration did not load");
    };
    assert_eq!(part.body.documents.len(), 1);
    assert_eq!(session.view().0, "classic", "page alone is not consent");

    let preferred = r#"<prefs preferred="app"/>"#;
    assert!(suggest::offer(session).is_none(), "a page alone suggests nothing");
    open(preferred, APP);
    assert_eq!(session.view().0, "classic");
    let offer = suggest::offer(session).unwrap().unwrap();
    assert_eq!((offer.suggestion.arrangement.first.0.as_str(), offer.can_try, offer.missing.len()), ("app", true, 0));
    session.command("view.map").unwrap();
    assert!(page.press("F9", Focus::Stage));
    assert_eq!(session.view().0, "map", "later frames preserve the chosen view");

    for docs in ["".into(), APP.replace("dna.page/1", "dna.page/2")] {
        session.command("view.app").unwrap();
        open(preferred, &docs);
        assert_eq!(session.view().0, "classic");
        let offer = suggest::offer(session).unwrap().unwrap();
        assert!(!offer.can_try && offer.missing[0].starts_with("App · "), "{:?}", offer.missing);
        assert!(session.command("arrange.try-suggestion").is_err());
        assert_eq!(session.view().0, "classic");
    }
}

/// Native-only: saves and reopens the App builder's choice through the real workbook service.
#[test]
fn forms_saves_and_undoes_the_opening_preference_as_presentation() {
    let page = Page::open();
    let session = page.session;
    let save = || {
        page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
            let mut bytes = Vec::new();
            workbook.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        })
    };
    session.command("view.forms").unwrap();
    session.command("forms.create").unwrap();
    page.settle();
    let before = session.stamp().unwrap();
    session.command("forms.prefer-app").unwrap();
    page.settle();
    assert_eq!(session.view().0, "forms");
    let preferred = session.stamp().unwrap();
    assert!(preferred.view > before.view);
    assert_eq!(preferred.model, before.model);
    let app_bytes = save();

    assert!(page.press("Ctrl+z", Focus::Stage));
    let classic_bytes = save();
    session.open("Planner.xlsx".into(), classic_bytes);
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(suggest::offer(session).is_none());
    session.open("Planner.xlsx".into(), app_bytes);
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(suggest::offer(session).unwrap().unwrap().can_try);

    session.command("view.forms").unwrap();
    session.command("forms.prefer-classic").unwrap();
    page.settle();
    session.open("Planner.xlsx".into(), save());
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(suggest::offer(session).is_none());
}

/// Native-only: a workbook that opens as its App shows nothing else until the person asks for the workbook.
#[test]
fn a_mini_app_opens_alone_and_shows_the_workbook_on_request() {
    use dna_kit::arrange::mini_app;
    let page = Page::open();
    let session = page.session;
    let menu = || dna_shell::workbook::probe(session)["view_menu"].clone();
    let save = || {
        page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
            let mut bytes = Vec::new();
            workbook.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        })
    };
    session.command("view.forms").unwrap();
    assert!(session.command("forms.open-as-app").is_err(), "there is no App yet");
    session.command("forms.create").unwrap();
    page.settle();
    let plain = save();
    session.command("forms.open-as-app").unwrap();
    page.settle();
    assert_eq!(session.view().0, "forms", "the maker stays where they are");
    assert!(mini_app::is_one(session) && !mini_app::shows_only_app(session));
    assert!(suggest::offer(session).is_none(), "it opens by itself, so nothing is offered");
    let mini = save();

    session.open("Loan.xlsx".into(), mini.clone());
    page.settle();
    assert_eq!(session.view().0, "app");
    assert!(mini_app::shows_only_app(session));
    assert!(session.command("view.classic").is_err());
    assert!(session.command("shell.search").is_err());
    let entries = menu()["entries"].clone();
    assert_eq!((entries.as_array().unwrap().len(), entries[0]["label"].as_str()), (1, Some("Show the workbook…")));

    session.command("app.show-workbook").unwrap();
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(session.offers_command("view.notebook"), "everything is offered again");
    session.command("app.only").unwrap();
    page.settle();
    assert_eq!(session.view().0, "app");

    // The App's one view is not the next workbook's.
    session.open("Planner.xlsx".into(), plain);
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(!mini_app::shows_only_app(session) && session.command("app.only").is_err());

    // The choice goes as it came, and the file offers its App once more.
    session.open("Loan.xlsx".into(), mini);
    page.settle();
    session.command("app.show-workbook").unwrap();
    page.settle();
    session.command("view.forms").unwrap();
    session.command("forms.prefer-app").unwrap();
    page.settle();
    assert!(!mini_app::is_one(session));
    session.open("Loan.xlsx".into(), save());
    page.settle();
    assert_eq!(session.view().0, "classic");
    assert!(suggest::offer(session).unwrap().unwrap().can_try);
}

/// Native-only: exercises the App and the App builder commands through the real workbook service.
#[test]
fn app_drafts_only_from_certain_workbook_signals_and_keeps_on_request() {
    use calc_skin::{AnchorId, Batch, Change, Page as PageDocument, PresentationChange, SourceRef, WorkbookPort};
    use std::num::NonZeroU128;

    let page = Page::open();
    let session = page.session;
    let at = page.at(2, 2);
    session.select_cell(page.at(1, 1));
    page.settle();
    assert!(page.press("8", Focus::Stage));
    assert!(page.press("Enter", Focus::Editor));
    session.command("view.app").unwrap();
    assert_eq!(
        session.command("app.draft-from-file"),
        Err(CommandError::Refused("No certain App inputs were found in this workbook.".into()))
    );
    assert_eq!(session.view().0, "app");

    page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
        let receipt = workbook.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::Validations {
                sheet: page.sheet.id(),
                rules: vec![calc_doc::Validation {
                    authored_copy: false,
                    source: None,
                    areas: vec![(2, 2, 2, 2)],
                    kind: "list".into(),
                    operator: "between".into(),
                    allow_blank: true,
                    show_input: true,
                    show_error: true,
                    in_cell_dropdown: true,
                    error_style: "stop".into(),
                    error_title: None,
                    ime_mode: None,
                    error: Some("Choose Small or Large".into()),
                    prompt_title: Some("Size".into()),
                    prompt: None,
                    formula1: Some(r#""Small,Large""#.into()),
                    formula2: None,
                }],
            }],
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
    });
    page.settle();
    let before = session.stamp().unwrap();
    session.command("app.draft-from-file").unwrap();
    page.settle();
    assert_eq!(session.view().0, "forms");
    assert_eq!(session.stamp().unwrap(), before);
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    assert!(part.body.documents.is_empty());
    assert!(part.body.anchors.is_empty());

    session.command("forms.keep-draft").unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    assert_eq!(part.body.documents.len(), 1);
    assert_eq!(part.body.anchors.len(), 1);
    assert!(part.body.preferred.is_none());
    let document: PageDocument = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let mut addresses = Vec::new();
    document.root.for_each_part(&mut |_, component, bind| {
        assert_eq!(component, "input");
        addresses.push(bind["value"].address.clone());
    });
    assert_eq!(addresses, ["Sheet1!B2"]);
    assert_eq!(session.stamp().unwrap().model, before.model);
    session.command("view.app").unwrap();
    assert_eq!(part.body.anchors[0].area, Some(calc_skin::grid::Area(at, at)));

    assert!(page.press("Ctrl+z", Focus::Stage));
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    assert!(part.body.documents.is_empty());
    assert!(part.body.anchors.is_empty());

    session.command("app.draft-from-file").unwrap();
    let stamp = session.stamp().unwrap();
    let a1 = page.at(1, 1);
    let area = calc_skin::grid::Area(a1, a1);
    let other = page.host.connect(
        Origin::User { view: ViewId("inspector".into()) },
        WritePolicy::Commit,
    );
    other.commit(Batch {
        id: "1".into(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes: vec![Change::Presentation(PresentationChange::Bind {
            anchor: AnchorId(NonZeroU128::new(1).unwrap()),
            source: SourceRef::Cells { sheet: page.sheet, areas: vec![area] },
        })],
    }).unwrap();
    // The page has not received the other author's change yet.
    session.command("forms.keep-draft").unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    assert!(part.body.documents.is_empty(), "a stale draft was accepted");
    assert_eq!(part.body.anchors[0].area, Some(area));

    session.command("view.app").unwrap();
    session.command("app.draft-from-file").unwrap();
    page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
        let receipt = workbook.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::Validations {
                sheet: page.sheet.id(),
                rules: Vec::new(),
            }],
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
    });
    session.command("forms.keep-draft").unwrap();
    page.settle();
    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::Conflict { .. })));
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    assert!(part.body.documents.is_empty());
    assert_eq!(part.body.anchors.len(), 1);
}

/// Native-only: opens the existing Form Controls fixture through the real workbook service.
#[test]
fn drafts_the_linked_cells_from_excel_form_controls() {
    let page = Page::open();
    let session = page.session;
    session.open(
        "Controls.xlsx".into(),
        include_bytes!("../../../crates/calc-doc/tests/fixtures/drawing/form-controls.xlsx").to_vec(),
    );
    page.settle();
    session.command("view.app").unwrap();
    session.command("app.draft-from-file").unwrap();
    session.command("forms.keep-draft").unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    let doc: calc_skin::Page = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let mut addresses = Vec::new();
    doc.root.for_each_part(&mut |_, _, bind| addresses.push(bind["value"].address.clone()));
    let expected: Vec<_> = (2..=8).map(|row| format!("Controls!B{row}")).collect();
    assert_eq!(addresses, expected);
}

/// Native-only: saves a protected worksheet and tests bound entry through the real service.
#[test]
fn only_the_unlocked_cell_of_a_protected_sheet_is_drafted_and_accepts_entry() {
    use calc_skin::WorkbookPort;
    use calc_skin::query::Query;

    let page = Page::open();
    let session = page.session;
    let original = page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
        let at = calc_host::value::CellKey::new(page.sheet.id(), 2, 2).unwrap();
        let mut styles = workbook.host().styles().as_ref().clone();
        let mut format = styles.cell_formats[0].clone();
        format.protection.get_or_insert_with(Default::default).locked = Some(false);
        let unlocked = styles.cell_formats.len() as u32;
        styles.cell_formats.push(format);
        let receipt = workbook.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![
                calc_host::CellEdit::Styles(Arc::new(styles)),
                calc_host::CellEdit::SetFormat { at, format: Some(unlocked) },
            ],
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
        save_protected(workbook, at.sheet())
    });
    session.open("Protected.xlsx".into(), original);
    page.settle();
    session.command("view.app").unwrap();
    session.command("app.draft-from-file").unwrap();
    session.command("forms.keep-draft").unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    let doc: calc_skin::Page = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let mut inputs = Vec::new();
    doc.root.for_each_part(&mut |_, _, bind| inputs.push(bind["value"].clone()));
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0].address, "Sheet1!B2");

    let sheet = session.summary().unwrap().sheets[0].sheet;
    let locked = Key(sheet.0, sheet.1, 1, 1);
    let rules = page.port.ask(query::Rules { at: locked }.request(), page::BUDGET);
    assert!(matches!(query::Rules::decode(rules.unwrap()).unwrap().body.refusal, Some(calc_skin::Refusal::Protected(_))));
    session.command("view.app").unwrap();
    let run = |command, args| {
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new(command),
            args,
        }).unwrap();
        page.settle();
    };
    run("app.draft-input", serde_json::json!([inputs[0], "42"]));
    run("app.commit-input", serde_json::json!(inputs[0]));
    assert_eq!(page.shown(Key(sheet.0, sheet.1, 2, 2)), "42");
}

/// Native-only: exercises the App and Forms commands through the real workbook service.
#[test]
fn forms_and_app_share_the_page_and_history() {
    use calc_skin::{Bound, Page as PageDocument, PageNode, WorkbookPort};
    use calc_skin::query::Query;
    use dna_kit::Invocation;
    use dna_kit::commands::CommandId;

    let page = Page::open();
    let session = page.session;
    let change = |command, args| {
        session.run(&Invocation { command: CommandId::new(command), args }).unwrap();
        page.settle();
        assert_eq!(session.seam(), Seam::Idle);
        assert_eq!(session.notice(), "");
    };
    let at = page.at(1, 1);
    let model = session.stamp().unwrap().model;
    change("view.forms", serde_json::Value::Null);
    change("forms.create", serde_json::Value::Null);
    change("forms.title", serde_json::json!("Planner"));
    change("forms.add-cell", serde_json::json!("Principal"));
    session.select_cell(page.at(2, 1));
    page.settle();
    change("forms.add-cell", serde_json::json!("Term"));
    change("forms.toggle-input", serde_json::Value::Null);
    assert_eq!(session.stamp().unwrap().model, model);
    let declaration = query::ViewPartOf::decode(page.port.ask(query::ViewPartOf.request(), page::BUDGET).unwrap()).unwrap();
    let document: PageDocument = serde_json::from_value(declaration.body.documents[0].body.clone()).unwrap();
    assert_eq!(document.title, "Planner");
    let PageNode::Stack { children } = document.root else { panic!("expected a Stack"); };
    let bindings: Vec<Bound> = children.into_iter().map(|child| {
        let PageNode::Part { bind, .. } = child else { panic!("expected a Part"); };
        bind["value"].clone()
    }).collect();

    // Views have no keys: the digit that showed the App does nothing now.
    page.press("Alt+Shift+5", Focus::Stage);
    assert_ne!(session.view().0, "app");
    session.command("view.app").unwrap();
    assert_eq!(session.view().0, "app");
    // The menu names the App as its workbook does.
    page.settle();
    let dna_kit::Live::Ready(part) = session.view_part() else { panic!("the workbook's pages are read") };
    let title = part.body.documents.iter().find(|held| held.view.0 == "app").unwrap().body["title"].as_str().unwrap().to_owned();
    assert!(!title.is_empty() && title != "App", "{title}");
    let menu = dna_shell::workbook::probe(session)["view_menu"].clone();
    assert_eq!(menu["label"], title);
    assert!(menu["entries"].as_array().unwrap().iter().any(|entry| entry["id"] == "views.app" && entry["label"] == title));
    assert!(!page.press("9", Focus::Stage));
    assert!(session.edit().is_none());
    change("app.draft-input", serde_json::json!([bindings[0], "42"]));
    change("app.draft-input", serde_json::json!([bindings[1], "13"]));
    assert_eq!(session.stamp().unwrap().model, model);
    assert_eq!(page.shown(at), "");
    change("app.apply-inputs", serde_json::Value::Null);
    assert_eq!(page.shown(at), "42");
    assert_eq!(page.shown(page.at(2, 1)), "13");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at), "");
    assert_eq!(page.shown(page.at(2, 1)), "");
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(page.shown(at), "42");
    assert_eq!(page.shown(page.at(2, 1)), "13");
}

/// One App with several pages: the menu, the keys, the buttons between pages, and what a page edit keeps.
#[test]
fn an_app_with_several_pages_is_one_document_and_each_page_is_reached_by_name() {
    use calc_skin::{Page as PageDocument, PageNode, WorkbookPort};
    use calc_skin::query::Query;
    use dna_kit::Invocation;
    use dna_kit::commands::CommandId;
    use serde_json::{Value, json};

    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        let done = session.run(&Invocation { command: CommandId::new(command), args });
        page.settle();
        done
    };
    let held = || -> PageDocument {
        let part = query::ViewPartOf::decode(page.port.ask(query::ViewPartOf.request(), page::BUDGET).unwrap()).unwrap();
        assert_eq!(part.body.documents.len(), 1);
        serde_json::from_value(part.body.documents[0].body.clone()).unwrap()
    };
    // Each page with the labels of its parts.
    let pages = || -> Vec<(String, Vec<String>)> {
        let PageNode::Tabs { tabs } = held().root else { panic!("an App with pages") };
        tabs.iter().map(|tab| {
            let PageNode::Stack { children } = &tab.body else { panic!("a page is a list of parts") };
            (tab.label.clone(), children.iter().map(|part| {
                let PageNode::Part { props, .. } = part else { panic!("a part") };
                props["label"].as_str().unwrap().to_owned()
            }).collect())
        }).collect()
    };
    let own = |held: &[(&str, &[&str])]| held.iter()
        .map(|(name, parts)| ((*name).to_owned(), parts.iter().map(|part| (*part).to_owned()).collect())).collect::<Vec<_>>();

    run("view.forms", Value::Null).unwrap();
    run("forms.create", Value::Null).unwrap();
    run("forms.add-cell", json!("Amount")).unwrap();
    let one = held();
    assert!(run("app.next-page", Value::Null).is_err());
    run("forms.add-page", Value::Null).unwrap();
    // A part is added to the page that shows, which is the new one.
    session.select_cell(page.at(2, 1));
    page.settle();
    run("forms.add-cell", json!("Term")).unwrap();
    assert_eq!(pages(), own(&[("Page 1", &["Amount"]), ("Page 2", &["Term"])]));
    run("forms.name-page", json!("Details")).unwrap();
    assert!(run("forms.name-page", json!("page 1")).is_err());
    run("forms.move-page-earlier", Value::Null).unwrap();
    run("forms.part-to-page", json!("Page 1")).unwrap();
    assert_eq!(pages(), own(&[("Details", &[]), ("Page 1", &["Amount", "Term"])]));
    // The window shows the page that has the part now, and its button follows the page's new name.
    run("forms.add-page-link", json!("Details")).unwrap();
    assert_eq!(pages()[1].1, ["Amount", "Term", "Details"]);
    run("app.go-to-page", json!("details")).unwrap_err();
    run("view.app", Value::Null).unwrap();
    run("app.go-to-page", json!("details")).unwrap();
    assert!(run("app.go-to-page", json!("Nowhere")).is_err());
    let model = session.stamp().unwrap();
    assert!(page.press("Ctrl+PageDown", Focus::Stage));
    assert!(page.press("Ctrl+PageDown", Focus::Stage));
    assert_eq!(session.stamp().unwrap(), model, "going to a page changes nothing in the workbook");
    run("view.forms", Value::Null).unwrap();
    // The builder shows the page the App showed: this one is removed with its parts, and Undo brings it back.
    run("forms.remove-page", Value::Null).unwrap();
    assert_eq!(held().root, PageNode::Stack { children: Vec::new() });
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    assert_eq!(pages()[1].1, ["Amount", "Term", "Details"]);
    assert_ne!(held().root, one.root);
}

/// Native-only: saves and applies an Excel Scenario Manager record through the App commands.
#[test]
fn app_saves_native_scenario_reviews_replay_and_undoes_it_once() {
    use calc_skin::query::Query;
    use calc_skin::{InventoryItem, InventoryKind, WorkbookPort};
    use serde_json::{Value, json};

    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new(command),
            args,
        }).unwrap();
        page.settle();
    };
    let set = |first: &str, second: &str| {
        page.host.with_session(SelectionCause::Open, |book| {
            for (row, text) in [(1, first), (2, second), (3, "=A1+A2")] {
                let sheet = book.host().sheets()[0].id();
                let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
                let edits = book.prepare_cell_entry(at, text).unwrap();
                let receipt = book.dispatch(SkinIntent::Edit { edits });
                assert!(receipt.accepted(), "{:?}", receipt.error);
            }
        });
        page.settle();
    };
    set("2", "3");
    run("view.forms", Value::Null);
    run("forms.create", Value::Null);
    session.select_cell(page.at(1, 1));
    page.settle();
    run("forms.add-cell", json!("First input"));
    session.select_cell(page.at(2, 1));
    page.settle();
    run("forms.add-cell", json!("Second input"));
    run("forms.add-scenario-picker", Value::Null);
    run("view.app", Value::Null);
    let before = session.stamp().unwrap();
    run("app.save-scenario", json!("What & If"));
    let Seam::Review(preview) = session.seam() else {
        panic!("review the scenario before saving");
    };
    assert!(preview.writes.is_empty());
    assert!(matches!(
        preview.properties.as_slice(),
        [calc_skin::ModelPropertyDiff::AddedScenario { values, .. }] if values.len() == 2
    ));
    assert_eq!(session.stamp(), Some(before));
    run("edit.apply-review", Value::Null);
    let saved = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let doc = calc_doc::open(Arc::new(MemorySource::new(saved.clone())), &OpenPolicy::default()).unwrap();
    let xml = String::from_utf8(doc.package().read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(xml.contains("<scenario name=\"What &amp; If\""));
    assert!(xml.contains("r=\"A1\" val=\"2\""));
    assert!(xml.contains("r=\"A2\" val=\"3\""));
    assert!(page.press("Ctrl+z", Focus::Stage));
    let inventory = query::Inventory { kinds: vec![InventoryKind::Scenarios] };
    assert!(query::Inventory::decode(
        page.port.ask(inventory.request(), page::BUDGET).unwrap()
    ).unwrap().body.is_empty());
    session.open("Scenarios.xlsx".into(), saved);
    page.settle();
    run("view.app", Value::Null);
    let answer = query::Inventory::decode(
        page.port.ask(inventory.request(), page::BUDGET).unwrap()
    ).unwrap();
    let [InventoryItem::Scenario(scenario)] = answer.body.as_slice() else {
        panic!("expected the scenario loaded from the worksheet");
    };
    let at = |row| Key(scenario.sheet.0, scenario.sheet.1, row, 1);
    set("4", "5");
    assert_eq!(page.shown(at(3)), "9");
    run("app.review-scenario", json!(scenario));
    let Seam::Review(preview) = session.seam() else {
        panic!("review the changing cells before applying");
    };
    assert_eq!(preview.writes.len(), 2);
    assert_eq!(page.shown(at(3)), "9");
    run("edit.apply-review", Value::Null);
    assert_eq!(page.shown(at(3)), "5");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at(3)), "9");
    run("app.reset-inputs", Value::Null);
    assert_eq!(page.shown(at(1)), "2");
    assert_eq!(page.shown(at(2)), "3");
    assert_eq!(page.shown(at(3)), "5");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at(3)), "9");
    set("4", "=5");
    let before = session.stamp().unwrap();
    run("app.review-scenario", json!(scenario));
    assert_eq!(session.seam(), Seam::Idle);
    assert_eq!(session.stamp(), Some(before));
    assert_eq!(page.shown(at(1)), "4");
}

/// Native-only: reads the page declaration back through the real workbook service.
#[test]
fn dc_54zkh__a_cell_offered_in_the_rail_is_added_without_selecting_it() {
    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session.run(&dna_kit::Invocation { command: dna_kit::commands::CommandId::new(command), args }).unwrap();
        page.settle();
    };
    run("view.forms", serde_json::Value::Null);
    run("forms.create", serde_json::Value::Null);
    let active = session.active();
    let model = session.stamp().unwrap().model;
    run("forms.add-cell", serde_json::json!({ "at": page.at(2, 1), "label": "Count" }));
    run("forms.add-cell", serde_json::json!({ "at": page.at(3, 1), "output": true }));
    assert_eq!(session.active(), active);
    assert_eq!(session.stamp().unwrap().model, model);
    let Live::Ready(part) = session.view_part() else { panic!("expected the App declaration") };
    let document: calc_skin::Page = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let mut parts = Vec::new();
    document.root.for_each_part(&mut |_, component, bind| {
        parts.push((component.to_owned(), bind["value"].address.clone()));
    });
    assert_eq!(parts, [("input".to_owned(), "Sheet1!A2".to_owned()), ("value".to_owned(), "Sheet1!A3".to_owned())]);
}

/// Native-only: this exercises the App command table without a browser print carrier.
#[test]
fn app_print_key_opens_the_executive_summary_and_escape_closes_it() {
    let page = Page::open();
    let session = page.session;
    session.command("view.forms").unwrap();
    session.command("forms.create").unwrap();
    page.settle();
    session.command("view.app").unwrap();
    page.settle();
    let before = session.stamp();
    assert!(page.press("Ctrl+p", Focus::Stage));
    assert_eq!(
        session.command("app.print-report"),
        Err(CommandError::Refused("The browser print carrier is unavailable.".into()))
    );
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(
        session.command("app.print-report"),
        Err(CommandError::Refused("Open the executive summary first".into()))
    );
    assert_eq!(session.stamp(), before);
}

/// Native-only: selects a chart through the real workbook carrier and returns with Escape.
#[test]
fn classic_chart_selection_keeps_the_active_cell_and_model() {
    use calc_skin::SourceRef;
    use dna_kit::{InputMode, Invocation, commands::CommandId};

    let page = Page::open();
    let session = page.session;
    session.open(
        "Charts.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let active = Key(sheet.0, sheet.1, 3, 3);
    session.select_cell(active);
    page.settle();
    let model = session.stamp().unwrap().model;
    let chart = SourceRef::Object { sheet, name: "Chart 1".into() };

    session.run(&Invocation {
        command: CommandId::new("grid.select-object"),
        args: serde_json::json!(chart),
    }).unwrap();
    page.settle();
    assert_eq!(session.mode(), InputMode::Object);
    assert_eq!(session.selection().unwrap().target, chart);
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.stamp().unwrap().model, model);

    assert!(page.press("Tab", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, SourceRef::Object {
        sheet,
        name: "Chart 2".into(),
    });
    assert!(page.press("Shift+Tab", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, chart);

    let chart_two = SourceRef::Object { sheet, name: "Chart 2".into() };
    session.run(&Invocation {
        command: CommandId::new("grid.select-object"),
        args: serde_json::json!((chart_two, true)),
    }).unwrap();
    page.settle();
    assert_eq!(session.mode(), InputMode::Object);
    assert_eq!(session.selection().unwrap().target, SourceRef::Objects {
        sheet,
        names: vec!["Chart 1".into(), "Chart 2".into()],
    });
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.stamp().unwrap().model, model);
    assert!(page.press("Shift+Tab", Focus::Stage));
    assert_eq!(session.selection().unwrap().target, chart);

    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    assert_eq!(session.selection().unwrap().target, SourceRef::Cells {
        sheet,
        areas: vec![calc_skin::grid::Area(active, active)],
    });
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: runs the Classic keymap and object commands on a workbook with charts.
#[test]
fn classic_merge_returns_from_object_selection_to_the_whole_cell() {
    use calc_skin::{SourceRef, grid::Area};
    let page = Page::open();
    let session = page.session;
    session.open(
        "Charts.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let active = Key(sheet.0, sheet.1, 15, 2);
    let merged = SourceRef::Cells { sheet, areas: vec![Area(active, Key(sheet.0, sheet.1, 16, 4))] };
    session.navigate(calc_skin::Target::Source(merged.clone()));
    page.settle();
    session.command("classic.merge-center").unwrap();
    page.settle();
    let model = session.stamp().unwrap().model;
    for escape in [true, false] {
        assert!(page.press("Ctrl+Alt+5", Focus::Stage));
        assert_eq!(session.mode(), InputMode::Object);
        if escape {
            assert!(page.press("Escape", Focus::Stage));
        } else {
            let chart = session.selection().unwrap().target;
            session.run(&dna_kit::Invocation {
                command: dna_kit::commands::CommandId::new("grid.select-object"),
                args: serde_json::json!((chart, true)),
            }).unwrap();
            page.settle();
        }
        assert_eq!(session.mode(), InputMode::Ready);
        assert_eq!(session.active(), Some(active));
        assert_eq!(session.selection().unwrap().target, merged);
        assert_eq!(session.stamp().unwrap().model, model);
    }
}

/// Native-only: drives the chart shortcut and AltGr through the live Classic keymap.
#[test]
fn classic_object_shortcut_respects_altgr_and_keeps_the_selected_cell() {
    let page = Page::open();
    let session = page.session;
    let initial = session.selection().unwrap();
    assert!(page.press("Ctrl+Alt+5", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Ready);
    assert_eq!(session.selection().unwrap(), initial);

    session.open(
        "Charts.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let active = Key(sheet.0, sheet.1, 3, 3);
    session.select_cell(active);
    page.settle();
    let model = session.stamp().unwrap().model;

    assert!(session.key(&KeyInput {
        key: "[".into(),
        ctrl: true,
        alt: true,
        shift: false,
        meta: false,
        alt_graph: true,
        composing: false,
    }, Focus::Stage));
    assert_eq!(session.edit().unwrap().text, "[");
    assert!(page.press("Escape", Focus::Stage));

    assert!(page.press("Ctrl+Alt+5", Focus::Stage));
    assert_eq!(session.mode(), InputMode::Object);
    assert_eq!(session.selection().unwrap().target, calc_skin::SourceRef::Object {
        sheet,
        name: "Chart 1".into(),
    });
    assert!(page.press("Escape", Focus::Stage));
    assert_eq!(session.active(), Some(active));
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: compares a live formula and a bound line chart from the reopened workbook.
#[test]
fn app_pins_live_values_and_line_chart_without_editing_the_workbook() {
    use calc_skin::query::Query;
    use calc_skin::{SourceRef, WorkbookPort};
    use serde_json::{Value, json};

    let page = Page::open();
    let session = page.session;
    session.open(
        "Charts.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let total = Key(sheet.0, sheet.1, 2, 4);
    let run = |command, args| {
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new(command),
            args,
        }).unwrap();
        page.settle();
    };
    run("calc.calculate", Value::Null);
    assert_eq!(page.shown(total), "20");
    run("view.forms", Value::Null);
    run("forms.create", Value::Null);
    session.select_cell(total);
    page.settle();
    run("forms.add-cell", json!("Total"));
    run("forms.add-chart", json!(SourceRef::Object { sheet, name: "Chart 3".into() }));
    run("view.app", Value::Null);
    let stamp = session.stamp();
    run("app.pin-baseline", Value::Null);
    assert_eq!(session.stamp(), stamp);
    let Live::Ready(part) = session.view_part() else { panic!("expected the App declaration"); };
    let document: calc_skin::Page = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let mut bindings = std::collections::BTreeMap::new();
    document.root.for_each_part(&mut |_, component, bind| {
        if let Some(bound) = bind.values().next() {
            bindings.insert(component.to_owned(), bound.clone());
        }
    });
    let numeric = query::NumericComparisonOf { bound: bindings["value"].clone() };
    let chart = |sheet| query::ChartImageOf {
        object: SourceRef::Object { sheet, name: "Chart 3".into() },
        comparison: Some(bindings["chart"].clone()),
    };
    let ask = |query| page.port.ask(query, page::BUDGET).unwrap();
    let compared = || query::NumericComparisonOf::decode(ask(numeric.request())).unwrap().body;
    let scope = query::CalculationScopeOf {
        inputs: Vec::new(),
        outputs: vec![bindings["value"].clone(), bindings["chart"].clone()],
    };
    let scope = query::CalculationScopeOf::decode(ask(scope.request())).unwrap().body;
    assert!(scope.outputs.iter().all(|output| output.source.is_some() && !output.linked), "{scope:?}");
    assert!(scope.formulas > 0 && !scope.fixed.is_empty() && scope.obstacles.is_empty(), "{scope:?}");
    let first = compared().expect("pin the calculated total");
    assert_eq!((first.baseline, first.current), (20f64.to_bits(), 20f64.to_bits()));
    page.host.with_session(SelectionCause::Open, |book| {
        let at = calc_host::value::CellKey::new(sheet.id(), 2, 2).unwrap();
        assert!(book.dispatch(SkinIntent::EnterCell { at, text: "30".into() }).accepted());
    });
    page.settle();
    let current = compared().expect("compare against the pinned publication");
    assert_eq!((current.baseline, current.current), (20f64.to_bits(), 38f64.to_bits()));
    let overlay = query::ChartImageOf::decode(ask(chart(sheet).request())).unwrap().body;
    assert!(overlay.compares_baseline && !overlay.uses_saved_values);
    let saved = page.host.with_session(SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Charts.xlsx".into(), saved);
    page.settle();
    assert_eq!(compared(), None);
    let reopened_sheet = session.summary().unwrap().sheets[0].sheet;
    assert!(!query::ChartImageOf::decode(ask(chart(reopened_sheet).request())).unwrap().body.compares_baseline);
}

/// Native-only: what Keep makes of an agent's page, through the real workbook service.
#[test]
fn dc_uzzx8__a_kept_page_has_a_chart_of_its_cells_in_one_step() {
    use serde_json::json;
    let page = Page::open();
    let session = page.session;
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let area = |to: (u32, u32)| json!(calc_skin::grid::Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, to.0, to.1)));
    let keep = |title: &str| {
        session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new(dna_kit::agent_page::KEEP),
            args: json!({ "title": title, "parts": [
                { "as": "text", "text": "Costs" }, { "as": "table", "label": "All", "at": area((3, 2)) }, { "as": "chart", "label": "Trend", "at": area((3, 2)), "bars": true },
            ] }),
        }).unwrap();
        page.settle();
    };
    let kept = || {
        let Live::Ready(part) = session.view_part() else { panic!("expected the App declaration") };
        part.body.documents.first().map(|document| {
            let page: calc_skin::Page = serde_json::from_value(document.body.clone()).unwrap();
            let mut parts = Vec::new();
            page.root.for_each_part(&mut |_, component, bind| parts.push((component.to_owned(), bind.values().next().map(|bound| bound.address.clone()))));
            parts
        })
    };
    keep("Costs");
    let once = kept().unwrap();
    assert_eq!(once.iter().map(|(component, _)| component.as_str()).collect::<Vec<_>>(), ["rich-prose", "data-frame", "range-chart"]);
    assert!(once[2].1.as_ref().unwrap().ends_with("A1:B3"), "{once:?}");
    keep("Costs again");
    assert_eq!(kept().unwrap().len(), 6);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(kept().unwrap().len(), 3);
}

/// Native-only: drives authoring commands and history through the real workbook service.
#[test]
fn forms_commands_change_control_order_labels_and_sources_without_model_edits() {
    let page = Page::open();
    let session = page.session;
    let run = |command, args| {
        session
            .run(&dna_kit::Invocation {
                command: dna_kit::commands::CommandId::new(command),
                args,
            })
            .unwrap();
        page.settle();
        assert_eq!(session.seam(), Seam::Idle);
        assert_eq!(session.notice(), "");
    };
    let controls = || {
        let Live::Ready(part) = session.view_part() else {
            panic!("missing view part");
        };
        let doc: calc_skin::Page =
            serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
        let calc_skin::PageNode::Stack { children } = doc.root else {
            panic!("expected a column");
        };
        children
            .into_iter()
            .map(|child| {
                let calc_skin::PageNode::Part {
                    id, bind, props, ..
                } = child
                else {
                    panic!("expected a control");
                };
                (
                    id,
                    bind["value"].address.clone(),
                    props["label"].as_str().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let nothing = serde_json::Value::Null;
    let model = session.stamp().unwrap().model;
    run("view.forms", nothing.clone());
    run("forms.create", nothing.clone());
    run("forms.add-cell", serde_json::json!("Rate"));
    session.select_cell(page.at(1, 2));
    page.settle();
    run("forms.add-cell", serde_json::json!("Term"));
    run("forms.select-part", serde_json::json!("cell-1"));
    run("forms.move-part-up", nothing.clone());
    run("forms.label-part", serde_json::json!("Term in months"));
    session.select_cell(page.at(2, 2));
    page.settle();
    run("forms.rebind-part", nothing.clone());
    assert_eq!(
        controls(),
        [
            ("cell-1".into(), "Sheet1!B2".into(), "Term in months".into()),
            ("cell-0".into(), "Sheet1!A1".into(), "Rate".into()),
        ]
    );
    run("forms.remove-part", nothing);
    assert_eq!(controls().len(), 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(controls()[0].0, "cell-1");
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: picks worksheet sources served by the real workbook port.
#[test]
fn forms_maker_binds_a_table_candidate_as_a_read_only_frame() {
    use calc_skin::query::Query;
    use calc_skin::{Evidence, PageNode, SourceRef, WorkbookPort};
    let page = Page::open();
    let session = page.session;
    session.open(
        "Tables.xlsx".into(),
        include_bytes!("../../../crates/calc-host/tests/fixtures/pivot/m5-structure/base-table.xlsx")
            .to_vec(),
    );
    page.settle();
    let sheet = session.summary().unwrap().sheets[0].sheet;
    let structure = query::StructureOf { scope: SourceRef::Sheet(sheet) };
    let answer = page.port.ask(structure.request(), page::BUDGET).unwrap();
    let Evidence::Derived { body, .. } = query::StructureOf::decode(answer).unwrap().body else {
        panic!("worksheet structure was unavailable");
    };
    let table = body.tables.iter().find(|table| table.name == "TblSrc").unwrap();
    let model = session.stamp().unwrap().model;
    session.command("view.forms").unwrap();
    session.command("forms.create").unwrap();
    page.settle();
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("forms.add-table"),
        args: serde_json::to_value(table).unwrap(),
    }).unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else { panic!("missing view part"); };
    let doc: calc_skin::Page = serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let PageNode::Stack { children } = doc.root else { panic!("expected a page stack"); };
    let [PageNode::Part { component, bind, .. }] = children.as_slice() else { panic!("expected a table control"); };
    assert_eq!(component, "data-frame");
    assert_eq!(bind["rows"].address, "TblSrc[#All]");
    // Bound by its name, so the part keeps showing the whole table when rows are added.
    assert_eq!(part.body.anchors[0].area, Some(table.area));
    assert_eq!(session.stamp().unwrap().model, model);
}

/// Native-only: checks the candidate rail's terminal output query against the live graph.
#[test]
fn forms_maker_offers_only_formulas_with_no_readers_as_outputs() {
    use calc_skin::query::Query;
    use calc_skin::{SourceRef, WorkbookPort};

    let page = Page::open();
    let session = page.session;
    for (column, entry) in [(1, "=1"), (2, "=A1+1"), (3, "=B1*2")] {
        let at = page.at(1, column);
        session.select_cell(at);
        page.settle();
        session.begin_edit(at, Some(entry.into()));
        assert!(page.press("Enter", Focus::Editor));
    }
    let query = query::OutputCandidates { scope: SourceRef::Sheet(page.sheet) };
    let answer = page.port.ask(query.request(), page::BUDGET).unwrap();
    assert_eq!(query::OutputCandidates::decode(answer).unwrap().body, [page.at(1, 3)]);
    session.command("view.forms").unwrap();
    session.command("forms.toggle-picker").unwrap();
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("forms.pick-cell"),
        args: serde_json::to_value(page.at(1, 3)).unwrap(),
    }).unwrap();
    page.settle();
    assert_eq!(session.active(), Some(page.at(1, 3)));
    assert!(session.edit().is_none());
}
/// Native-only: prepares a reader page and observes its live value through the real workbook port.
#[test]
fn forms_maker_authors_reader_prose_bound_to_the_selected_cell() {
    use calc_skin::query::Query;
    use calc_skin::{PageNode, RawValue, RowWindow, WorkbookPort};
    let page = Page::open();
    let session = page.session;
    let at = page.at(1, 1);
    session.begin_edit(at, Some("=2+5".into()));
    assert!(page.press("Enter", Focus::Editor));
    session.select_cell(at);
    page.settle();
    let model = session.stamp().unwrap().model;
    session.command("view.forms").unwrap();
    session.command("forms.create").unwrap();
    page.settle();
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("forms.add-prose"),
            args: serde_json::json!({"text": "Calculated amount {=value}", "bind_selected": true}),
        })
        .unwrap();
    page.settle();
    let Live::Ready(part) = session.view_part() else {
        panic!("missing view part");
    };
    let document: calc_skin::Page =
        serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
    let PageNode::Stack { children } = document.root else {
        panic!("expected a page");
    };
    let [
        PageNode::Part {
            component,
            bind,
            props,
            ..
        },
    ] = children.as_slice()
    else {
        panic!("expected reader prose");
    };
    assert_eq!(component, "rich-prose");
    assert_eq!(props["text"], "Calculated amount {=value}");
    assert_eq!(bind["value"].address, "Sheet1!A1");
    let source = query::ResolveBound {
        bound: bind["value"].clone(),
    };
    let ask = |query| {
        page.port
            .ask(query, page::BUDGET)
            .unwrap()
    };
    let resolved = query::ResolveBound::decode(ask(source.request()))
        .unwrap()
        .body;
    let rows = query::Rows {
        source: resolved,
        filter: Vec::new(),
        sort: Vec::new(),
        window: RowWindow {
            offset: 0,
            limit: 1,
        },
    };
    let shown = query::Rows::decode(ask(rows.request())).unwrap().body;
    assert_eq!(shown.rows[0].cells[0].text, "7");
    assert!(matches!(
        shown.rows[0].cells[0].shown.value,
        RawValue::Number { .. }
    ));
    assert!(matches!(
        shown.rows[0].cells[0].shown.provenance,
        calc_skin::Provenance::Calculated { .. }
    ));
    assert_eq!(session.stamp().unwrap().model, model);
}
/// Native-only: binds an existing Excel chart and reopens the authored App page.
#[test]
fn forms_maker_reopens_a_bound_workbook_chart_and_reads_its_image() {
    use calc_skin::query::Query;
    use calc_skin::{InventoryItem, InventoryKind, PageNode, SourceRef, WorkbookPort};

    let page = Page::open();
    let session = page.session;
    session.open(
        "Charts.xlsx".into(),
        include_bytes!(
            "../../../crates/calc-doc/tests/fixtures/preserved_sheets/chart-sheet-and-embedded.xlsx"
        )
        .to_vec(),
    );
    page.settle();
    let ask = |query| {
        page.port
            .ask(query, page::BUDGET)
            .unwrap()
    };
    let inventory = query::Inventory {
        kinds: vec![InventoryKind::Charts],
    };
    let worksheet = session
        .summary()
        .unwrap()
        .sheets
        .into_iter()
        .find(|sheet| sheet.worksheet)
        .unwrap();
    let chart = query::Inventory::decode(ask(inventory.request()))
        .unwrap()
        .body
        .into_iter()
        .find_map(|item| match item {
            InventoryItem::Chart {
                object: source @ SourceRef::Object { sheet, .. },
            } if sheet == worksheet.sheet => Some(source),
            _ => None,
        })
        .expect("the worksheet has an embedded chart");
    session.command("view.forms").unwrap();
    session.command("forms.create").unwrap();
    page.settle();
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("forms.add-chart"),
            args: serde_json::to_value(chart).unwrap(),
        })
        .unwrap();
    page.settle();
    let model = session.stamp().unwrap().model;
    let bound = || {
        let Live::Ready(part) = session.view_part() else {
            panic!("missing view part");
        };
        let page: calc_skin::Page =
            serde_json::from_value(part.body.documents[0].body.clone()).unwrap();
        let PageNode::Stack { children } = page.root else {
            panic!("expected the app page");
        };
        let [
            PageNode::Part {
                component, bind, ..
            },
        ] = children.as_slice()
        else {
            panic!("expected one chart control");
        };
        assert_eq!(component, "chart");
        bind["object"].clone()
    };
    let binding = bound();
    let bytes = page
        .host
        .with_session(calc_skin::SelectionCause::Open, |workbook| {
            let mut bytes = Vec::new();
            workbook
                .save(&calc_host::SavePolicy::default(), &mut bytes)
                .unwrap();
            bytes
        });
    assert_eq!(session.stamp().unwrap().model, model);
    session.open("Charts.xlsx".into(), bytes);
    page.settle();
    assert_eq!(bound(), binding);
    let source = query::ResolveBound { bound: binding.clone() };
    let resolved = query::ResolveBound::decode(ask(source.request()))
        .unwrap()
        .body;
    let SourceRef::Object { sheet, name } = &resolved else {
        panic!("expected the bound chart");
    };
    let sheet_name = session.summary().unwrap().sheets.into_iter()
        .find(|entry| entry.sheet == *sheet).unwrap().name;
    let alias = query::ResolveBound {
        bound: calc_skin::Bound {
            address: format!("obj:{}/{name}", calc_skin::address::quoted_sheet(&sheet_name)),
            ..binding
        },
    };
    assert_eq!(query::ResolveBound::decode(ask(alias.request())).unwrap().body, resolved);
    let drawing = query::ChartImageOf { object: resolved, comparison: None };
    let chart = query::ChartImageOf::decode(ask(drawing.request())).unwrap().body;
    assert!(chart.data_url.starts_with("data:image/svg+xml;base64,PHN2Zy"));
    assert!(!chart.label.is_empty());
}
/// Native-only: drives App clock commands through the workbook connection.
#[test]
fn app_clock_step_controls_a_workbook_source_and_keeps_its_formula() {
    use calc_skin::{
        AnchorId, Batch, Bound, Change, DocId, ModelChange, Page as Declaration, PageNode,
        PresentationChange, SourceRef, WorkbookPort, grid::Area,
    };
    use std::num::NonZeroU128;

    let page = Page::open();
    page.offer_inspector_view();
    page.host.enable_model_clock();
    let session = page.session;
    let at = |col| page.at(1, col);
    let formula = r#"=RTD("DnaCalc.Clock",,"stock","tick",B1,C1,D1,E1)"#;
    let mut changes: Vec<_> = [formula, "2", "FALSE", "0", "0", "=A1>=3"]
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            Change::Model(ModelChange::Enter {
                at: at(index as u32 + 1),
                text: text.into(),
                over: false,
            })
        })
        .collect();
    let mut bind = std::collections::BTreeMap::new();
    for (index, slot) in ["tick", "rate", "running", "step", "reset", "stopped"]
        .into_iter()
        .enumerate()
    {
        let anchor = AnchorId(NonZeroU128::new(index as u128 + 1).unwrap());
        let key = at(index as u32 + 1);
        bind.insert(
            slot.into(),
            Bound {
                anchor,
                address: format!("Sheet1!{}1", char::from(b'A' + index as u8)),
            },
        );
        changes.push(Change::Presentation(PresentationChange::Bind {
            anchor,
            source: SourceRef::Cells {
                sheet: page.sheet,
                areas: vec![Area(key, key)],
            },
        }));
    }
    let body = Declaration {
        schema: calc_skin::PageSchema::V1,
        title: "Clock controls".into(),
        input: calc_skin::InputPolicy::Live,
        root: PageNode::Part {
            id: "clock".into(),
            component: "clock".into(),
            bind,
            props: Default::default(),
        },
    };
    let doc_id = DocId(NonZeroU128::new(12).unwrap());
    changes.push(Change::Presentation(PresentationChange::CreateDoc {
        doc: doc_id,
        view: ViewId("app".into()),
        sheet: None,
        schema: 1,
        expect_view_rev: Some(session.stamp().unwrap().view),
        body: serde_json::to_value(body).unwrap(),
    }));
    let author = page.host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    author
        .commit(Batch {
            id: "500".into(),
            workbook: None,
            base: None,
            expects: vec![],
            selection_seq: None,
            label: None,
            changes,
        })
        .unwrap();
    page.settle();
    session.command("view.app").unwrap();
    page.settle();
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("clock.control"),
            args: serde_json::json!([doc_id, "clock", "Step", null]),
        })
        .unwrap();
    page.settle();
    assert_eq!(page.shown(at(1)), "1", "{}", session.notice());
    assert_eq!(page.shown(at(3)), "FALSE");
    assert_eq!(page.shown(at(4)), "1");
    let formula_query = query::Formula { at: at(1) };
    use calc_skin::query::Query;
    let answer = page
        .port
        .ask(formula_query.request(), page::BUDGET)
        .unwrap();
    assert_eq!(query::Formula::decode(answer).unwrap().body.input, formula);
    session.command("view.inspector").unwrap();
    page.settle();
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("clock.control"),
            args: serde_json::json!([doc_id, "clock", "Reset", null]),
        })
        .unwrap();
    page.settle();
    assert_eq!(page.shown(at(1)), "0");
    assert_eq!(page.shown(at(5)), "1");
}
/// Native-only: exercises the live shell's one keymap and workbook session.
#[test]
fn trying_on_a_keymap_is_reversible_and_preserves_workbook_stamps() {
    let page = Page::open();
    page.offer_inspector_view();
    let session = page.session;
    let before = session.stamp();
    let manifest = serde_json::json!({
        "schema": "dna.skin/1",
        "id": "calm-dark-audit",
        "name": "Calm Dark Audit",
        "extends": "dna:default",
        "theme": {
            "base": "cockpit-dark",
            "density": "working",
            "overrides": {"formula.font.size": "15.5px"}
        },
        "commands": [{
            "id": "skin.show-inspector",
            "label": "Show Inspector",
            "steps": [["view.inspector", null]]
        }, {
            "id": "skin.edit",
            "label": "Edit the active cell",
            "steps": [["grid.edit-cell", null]]
        }],
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [{
                "when": "view:classic && mode:ready",
                "chord": "Ctrl+Shift+E",
                "command": "grid.edit-cell"
            }]
        }
    });
    session
        .run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("studio.try-on"),
            args: manifest.clone(),
        })
        .unwrap();
    page.settle();
    assert_eq!(session.stamp(), before);
    assert_eq!(session.view(), ViewId("classic".into()));
    // Classic keeps its keys and commands.
    assert!(session.command("skin.show-inspector").is_err());
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
    assert!(page.press("Escape", Focus::Editor));
    let mut collision = manifest;
    collision["keymap"]["bindings"][0]["chord"] = serde_json::json!("Ctrl+E");
    assert!(session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("studio.try-on"),
        args: collision,
    }).is_err());
    session.command("studio.close").unwrap();
    // A view made from the skin has them.
    make_view(&page);
    assert_eq!(session.view(), ViewId("custom.calm-dark-audit".into()));
    assert!(page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(session.edit().is_some());
    assert!(page.press("Escape", Focus::Editor));
    assert!(session.edit().is_none());
    session.command(own("custom.calm-dark-audit", "skin.show-inspector")).unwrap();
    assert_eq!(session.view(), ViewId("inspector".into()));
    page.settle();
    session.command("arrange.discard-suggestion").unwrap();
    page.settle();
    assert_eq!(session.view(), ViewId("classic".into()));
    assert!(session.command("skin.show-inspector").is_err());
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
    assert!(session.edit().is_some());
    assert_eq!(session.stamp(), before);
}

/// Native-only: saves and reopens a kept skin through the same workbook service as the UI.
#[test]
fn keeping_a_skin_for_file_is_one_undoable_presentation_change() {
    const FUTURE: &str = r#"<skin id="later" schema="2" extra="keep"><future/></skin>"#;
    let page = Page::open();
    let session = page.session;
    let namespace = "urn:dnacalc:views:v1";
    let package = calc_doc::write_session(&calc_doc::SessionFile {
        sheet: "Review".into(),
        formula: None,
        constants: Vec::new(),
        custom: Some(calc_doc::CustomXmlItem {
            namespace: namespace.into(),
            content: format!(
                r#"<dnaViews xmlns="{namespace}" version="1"><skins>{FUTURE}</skins></dnaViews>"#,
            )
            .into_bytes(),
        }),
        date_1904: false,
        cached: None,
        vba: None,
        look: None,
    })
    .unwrap();
    session.open("Review.xlsx".into(), package);
    page.settle();
    let before = session.stamp().unwrap();
    let manifest = serde_json::json!({
        "schema": "dna.skin/1",
        "id": "review",
        "name": "Review & notes",
        "theme": { "base": "cockpit-dark", "density": "working" },
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [{ "when": "view:classic && mode:ready", "chord": "Ctrl+Shift+E", "command": "grid.edit-cell" }]
        }
    });
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("studio.try-on"),
        args: manifest,
    }).unwrap();
    page.settle();
    assert_eq!(session.stamp(), Some(before));
    session.command("studio.keep-file").unwrap();
    page.settle();
    let kept = session.stamp().unwrap();
    assert_eq!(kept.model, before.model);
    assert!(kept.view > before.view);
    let saved = page.host.with_session(calc_skin::SelectionCause::Open, |workbook| {
        let mut bytes = Vec::new();
        workbook.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let document =
        calc_doc::open(Arc::new(MemorySource::new(saved.clone())), &OpenPolicy::default()).unwrap();
    let xml = document
        .package()
        .parts()
        .iter()
        .filter(|part| part.name().starts_with("customXml/"))
        .map(|part| document.package().read_part(part.name()).unwrap())
        .find(|bytes| bytes.windows(b"<dnaViews".len()).any(|bytes| bytes == b"<dnaViews"))
        .expect("the saved view part");
    let xml = String::from_utf8(xml).unwrap();
    assert!(xml.contains(FUTURE));
    assert!(xml.contains(r#"id="review">"#));

    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before.model);
    let Live::Ready(undone) = session.view_part() else { panic!("no view part") };
    assert!(undone.body.skin.is_none());

    session.open("Review.xlsx".into(), saved);
    page.settle();
    let Live::Ready(reopened) = session.view_part() else { panic!("no view part") };
    let skin = reopened.body.skin.expect("kept skin");
    assert_eq!(skin.name, "Review & notes");
    assert_eq!(skin.theme.base, "cockpit-dark");
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
}

/// Native-only: carries an agent offer through the workbook port and the shell command table.
#[test]
fn trying_on_an_agent_skin_requires_the_operators_choice() {
    // The skin of this test names Inspector as a view.
    use calc_skin::{Operation, WorkbookPort};

    let page = Page::open();
    page.offer_inspector_view();
    let session = page.session;
    let before = session.stamp().unwrap();
    let agent = page.host.connect(
        Origin::Agent { agent: "Review assistant".into(), proposal: "review".into() },
        WritePolicy::Propose,
    );
    let skin = serde_json::from_value(serde_json::json!({
        "schema": "dna.skin/1",
        "id": "review",
        "name": "Review",
        "theme": { "base": "cockpit-dark", "density": "working" },

        "shell": { "panels": { "right": [{ "id": "inspector.trace", "width_px": 320 }] } },
        "views": { "classic": { "provenance_tints": true } },
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [{
                "when": "view:classic && mode:ready",
                "chord": "Ctrl+Shift+E",
                "command": "grid.edit-cell"
            }]
        }
    })).unwrap();
    assert_eq!(agent.run(Operation::TryOn {
        expected: before,
        look: calc_skin::TryOnPayload::Skin(Box::new(skin)),
    }).unwrap(), before);
    page.settle();
    assert_eq!(session.look_offer().unwrap().agent, "Review assistant");

    assert!(session.skin_panel("inspector.trace").is_none());
    assert!(session.view_setting("classic", "provenance_tints").is_none());
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
    assert!(page.press("Escape", Focus::Editor));

    session.command("studio.try-agent").unwrap();
    page.settle();

    assert!(session.look_offer().is_none());
    // Classic takes the look, and keeps its panels, its cells and its keys.
    assert!(session.skin_panel("inspector.trace").is_none());
    assert!(session.view_setting("classic", "provenance_tints").is_none());
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
    assert!(page.press("Escape", Focus::Editor));
    // Another built-in view takes the panel.
    session.command("view.inspector").unwrap();
    page.settle();
    let (_, side, width) = session.skin_panel("inspector.trace").unwrap();
    assert_eq!((side, width), (dna_kit::DockSide::Right, Some(320)));
    session.command("view.classic").unwrap();
    page.settle();

    assert!(page.press("Escape", Focus::Stage));
    assert!(session.skin_panel("inspector.trace").is_none());
    assert!(session.view_setting("classic", "provenance_tints").is_none());
    assert!(page.press("F2", Focus::Stage));
    assert_eq!(session.stamp(), Some(before));
}

/// Native-only: preserves the live model while a bound agent App page is tried and kept.
#[test]
fn keeping_an_agent_app_page_changes_the_view_part_once() {
    use calc_skin::{
        AnchorId, Batch, Bound, Change, InputPolicy, Operation, Page as Declaration,
        PageNode, PageSchema, PresentationChange, SourceRef, TryOnPayload, WorkbookPort,
    };
    use calc_skin::grid::Area;
    use std::num::NonZeroU128;

    let page = Page::open();
    let session = page.session;
    let at = page.at(1, 1);
    let initial = session.stamp().unwrap();
    let anchor = AnchorId(NonZeroU128::new(77).unwrap());
    let sheet = session.summary().unwrap().sheets[0].name.clone();
    session.submit(Batch {
        id: String::new(),
        workbook: Some(initial.workbook),
        base: Some(initial.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Bind source for App".into()),
        changes: vec![Change::Presentation(PresentationChange::Bind {
            anchor,
            source: SourceRef::Cells {
                sheet: page.sheet,
                areas: vec![Area(at, at)],
            },
        })],
    });
    page.settle();

    let before = session.stamp().unwrap();
    let source = Bound {
        anchor,
        address: format!("{}!A1", calc_skin::address::quoted_sheet(&sheet)),
    };
    let document = Declaration {
        schema: PageSchema::V1,
        title: "Operator planner".into(),
        input: InputPolicy::Live,
        root: PageNode::Part {
            id: "assumption".into(),
            component: "input".into(),
            bind: [("value".into(), source)].into(),
            props: Default::default(),
        },
    };
    let agent = page.host.connect(
        Origin::Agent { agent: "Planner assistant".into(), proposal: "planner".into() },
        WritePolicy::Propose,
    );
    agent.run(Operation::TryOn {
        expected: before,
        look: TryOnPayload::Page(Box::new(document.clone())),
    }).unwrap();
    page.settle();
    session.command("studio.try-agent").unwrap();
    page.settle();
    assert_eq!(session.view().0, "app");
    assert_eq!(session.stamp(), Some(before));
    let Live::Ready(previewed) = session.view_part() else { panic!("no view part") };
    assert!(previewed.body.documents.is_empty());
    session.command("app.keep-preview").unwrap();
    page.settle();
    let kept = session.stamp().unwrap();
    assert_eq!(kept.model, before.model);
    assert_eq!(kept.view.0, before.view.0 + 1);
    let Live::Ready(saved) = session.view_part() else { panic!("no view part") };
    assert_eq!(saved.body.documents.len(), 1);
    assert_eq!(serde_json::from_value::<Declaration>(saved.body.documents[0].body.clone()).unwrap(), document);
    session.command("edit.undo").unwrap();
    page.settle();
    let Live::Ready(undone) = session.view_part() else { panic!("no view part") };
    assert!(undone.body.documents.is_empty());
    assert_eq!(session.stamp().unwrap().model, before.model);
}

/// Native-only: drives the installed shell commands and the workbook carrier together.
#[test]
fn operator_reviews_and_accepts_the_selected_proposal_from_the_shell() {
    use calc_skin::{
        Batch, Change, ModelChange, Operation, Proposal, ProposalId, ProposalStatus,
        ProposalUnit, UnitId, WorkbookPort, query,
    };
    use dna_kit::{Invocation, Live, commands::CommandId};

    let page = Page::open();
    let session = page.session;
    let a = page.at(1, 1);
    let b = page.at(1, 2);
    let initial = session.stamp().unwrap();
    let enter = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let batch = |stamp: calc_skin::Stamp, changes| Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes,
    };
    session.submit(batch(initial, vec![enter(a, "3"), enter(b, "=A1*2")]));
    page.settle();
    let before = session.stamp().unwrap();
    let proposals = session.watch(query::Proposals);
    let agent = page.host.connect(
        Origin::Agent { agent: "Planner assistant".into(), proposal: "edit-assumptions".into() },
        WritePolicy::Propose,
    );
    let proposal = ProposalId("edit-assumptions".into());
    let selected = UnitId("try-4".into());
    agent.run(Operation::Propose(Proposal {
        at: before,
        intent: "Review a different assumption".into(),
        units: vec![ProposalUnit {
            id: selected.clone(),
            needs: Vec::new(),
            batch: batch(before, vec![enter(a, "4")]),
        }],
    })).unwrap();
    page.settle();
    let run = |command, args| session.run(&Invocation {
        command: CommandId::new(command),
        args,
    });
    run("proposal.open", serde_json::to_value(&proposal).unwrap()).unwrap();
    page.settle();
    run("proposal.toggle-unit", serde_json::to_value(&selected).unwrap()).unwrap();
    session.command("proposal.preview").unwrap();
    page.settle();
    assert_eq!(session.stamp(), Some(before));
    session.command("proposal.accept").unwrap();
    page.settle();
    let after = session.stamp().unwrap();
    assert_eq!(after.model.0, before.model.0 + 1);
    assert_eq!(after.view.0, before.view.0 + 1);
    let Live::Ready(proposals) = session.read(proposals) else { panic!("no proposal answer") };
    assert_eq!(proposals.body[0].units[0].status, ProposalStatus::Accepted);
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, after.model.0 + 1);
    run("proposal.trail", serde_json::json!(false)).unwrap();
    page.settle();
    let Live::Ready(view) = session.view_part() else { panic!("no ViewPart answer") };
    assert!(!view.body.trail.enabled);
    assert_eq!(view.body.trail.events.len(), 2);
}

#[test]
fn calculation_shortcuts_reach_the_workbook_and_worksheet_route() {
    let page = Page::open();
    let at = page.at(1, 1);
    page.session.select_cell(at);
    page.session.begin_edit(at, Some("=1+2".into()));
    page.session.commit_edit();
    page.settle();
    assert_eq!(page.shown(at), "3");
    for key in ["Shift+F9", "Ctrl+Alt+F9", "Ctrl+Alt+Shift+F9"] {
        let before = page.session.stamp().unwrap().calc;
        assert!(page.press(key, Focus::Stage), "registered calculation key {key}");
        let after = page.session.stamp().unwrap().calc;
        assert!(after.0 > before.0, "publication after {key}");
    }
}


/// Native-only: exercises the key trial over an in-process workbook session.
#[test]
fn isolated_studio_keys_leave_workbook_mode_and_values_alone() {
    use dna_kit::{Invocation, commands::CommandId};

    let page = Page::open();
    let session = page.session;
    let original = session.stamp();
    let declaration = serde_json::json!({
        "schema": "dna.skin/1", "id": "keys", "name": "Audit keys",
        "theme": { "base": "cockpit-light", "density": "working" },
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [{
                "when": "view:classic && mode:ready",
                "chord": "Ctrl+Shift+E", "command": "grid.edit-cell"
            }]
        }
    });
    let skin: calc_skin::SkinManifest = serde_json::from_value(declaration.clone()).unwrap();
    let (view, _) = dna_skin_runtime::skin::as_view(&skin, ViewId("custom.keys".into()));
    let key = |name: &str, ctrl, shift| KeyInput {
        key: name.into(), ctrl, shift, alt: false, meta: false, alt_graph: false, composing: false,
    };
    let mode = dna_kit::InputMode::Ready;
    assert!(session.trial_key(&view, &key("F9", false, true), mode).unwrap().is_some());
    let edited = session.trial_key(&view, &key("e", true, true), mode).unwrap().unwrap();
    assert_eq!(edited.0.as_str(), "grid.edit-cell");
    assert_eq!(session.mode(), mode);
    assert_eq!(session.stamp(), original);
    session.run(&Invocation {
        command: CommandId::new("studio.try-on"),
        args: serde_json::Value::String(declaration.to_string()),
    }).unwrap();
    make_view(&page);
    assert!(page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("Escape", Focus::Editor));
    session.command("studio.restore-classic").unwrap();
    page.settle();
    assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
    assert!(page.press("F2", Focus::Stage));
    assert_eq!(session.stamp(), original);
}

/// Native-only: exercises Model map commands on the shell's workbook carrier.
#[test]
fn map_rewiring_previews_the_single_operand_and_keeps_one_undo_step() {
    use calc_skin::query::{Query, ReferenceOperandsOf};
    use calc_skin::WorkbookPort;

    let page = Page::open();
    let session = page.session;
    let caller = page.at(1, 3);
    let enter = |at, text: &str| {
        session.select_cell(at);
        page.settle();
        session.begin_edit(at, Some(text.into()));
        session.commit_edit();
        page.settle();
    };
    enter(page.at(1, 1), "3");
    enter(page.at(1, 2), "7");
    enter(caller, "=A1+A1");
    assert_eq!(page.shown(caller), "6");
    assert!(!page.press("Ctrl+Alt+4", Focus::Stage));
    session.command("view.map").unwrap();
    assert_eq!(session.view().0, "map");
    assert_eq!(session.active(), Some(caller));
    assert!(page.press("w", Focus::Stage));
    let read = ReferenceOperandsOf { at: caller };
    let operands = ReferenceOperandsOf::decode(page.port.ask(read.request(), page::BUDGET).unwrap()).unwrap();
    session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("map.replace"),
        args: serde_json::json!({
            "at": caller, "expected_old": operands.body.formula,
            "occurrence": operands.body.operands[1].span, "with": "B1",
            "stamp": operands.stamp,
        }),
    }).unwrap();
    page.settle();
    assert!(matches!(session.seam(), dna_kit::Seam::Review(_)));
    assert_eq!(page.shown(caller), "6");
    session.command("edit.apply-review").unwrap();
    page.settle();
    assert_eq!(page.shown(caller), "10");
    session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(caller), "6");
    assert_eq!(session.active(), Some(caller));
}

/// Native-only: exercises the selection border insertion command through the typed workbook port.
#[test]
fn shift_border_drop_inserts_the_range_and_rewrites_both_displaced_and_moved_references() {
    use calc_skin::InsertShift;
    use calc_skin::grid::Area;

    let page = Page::open();
    let session = page.session;
    author_insert_range_cells(
        &page,
        &[
            (2, 2, "10"),
            (3, 2, "20"),
            (4, 2, "30"),
            (5, 2, "40"),
            (2, 4, "=B2"),
            (3, 4, "=B4"),
        ],
    );
    let source = Area(page.at(2, 2), page.at(3, 2));
    let destination = Area(page.at(5, 2), page.at(6, 2));
    let base = submit_insert_range(&page, source, destination, InsertShift::Down, false);
    assert_eq!(
        (2..=5)
            .map(|row| page.shown(page.at(row, 2)))
            .collect::<Vec<_>>(),
        ["30", "10", "20", "40"],
    );
    assert_eq!(page.shown(page.at(2, 4)), "10");
    assert_eq!(page.shown(page.at(3, 4)), "30");
    assert_eq!(session.active(), Some(page.at(3, 2)));
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 1);
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(
        (2..=5)
            .map(|row| page.shown(page.at(row, 2)))
            .collect::<Vec<_>>(),
        ["10", "20", "30", "40"],
    );
    assert_eq!(page.shown(page.at(2, 4)), "10");
    assert_eq!(page.shown(page.at(3, 4)), "30");
    assert_eq!(session.active(), Some(source.0));
    assert_eq!(session.stamp().unwrap().model.0, base.0 + 2);
}

/// Native-only: exercises the row boundary immediately before the source of a cut.
#[test]
fn shift_border_drop_inserts_before_the_row_immediately_above_the_source() {
    use calc_skin::InsertShift;
    use calc_skin::grid::Area;

    let page = Page::open();
    author_insert_range_cells(
        &page,
        &[
            (2, 2, "10"),
            (3, 2, "20"),
            (4, 2, "30"),
            (5, 2, "40"),
            (2, 4, "=B3"),
        ],
    );
    let source = Area(page.at(4, 2), page.at(5, 2));
    let destination = Area(page.at(3, 2), page.at(4, 2));
    let base = submit_insert_range(&page, source, destination, InsertShift::Down, false);
    assert_eq!(
        (2..=5)
            .map(|row| page.shown(page.at(row, 2)))
            .collect::<Vec<_>>(),
        ["10", "30", "40", "20"],
    );
    assert_eq!(page.shown(page.at(2, 4)), "20");
    assert_eq!(page.session.active(), Some(destination.0));
    assert_eq!(page.session.stamp().unwrap().model.0, base.0 + 1);
}

/// Native-only: exercises Ctrl+Shift copying along a row through the same command.
#[test]
fn shift_border_drop_copies_into_inserted_columns_with_relative_references() {
    use calc_skin::InsertShift;
    use calc_skin::grid::Area;

    let page = Page::open();
    author_insert_range_cells(
        &page,
        &[
            (2, 2, "left"),
            (2, 3, "=LEN(B2)"),
            (2, 4, "middle"),
            (2, 5, "end"),
            (4, 4, "=E2"),
        ],
    );
    let source = Area(page.at(2, 2), page.at(2, 3));
    let destination = Area(page.at(2, 5), page.at(2, 6));
    let base = submit_insert_range(&page, source, destination, InsertShift::Right, true);
    assert_eq!(
        (2..=7)
            .map(|column| page.shown(page.at(2, column)))
            .collect::<Vec<_>>(),
        ["left", "4", "middle", "left", "4", "end"],
    );
    assert_eq!(page.shown(page.at(4, 4)), "end");
    assert_eq!(page.session.active(), Some(destination.0));
    assert_eq!(page.session.stamp().unwrap().model.0, base.0 + 1);

    page.session.select_cell(destination.1);
    page.settle();
    assert!(page.press("F2", Focus::Stage));
    assert_eq!(page.session.edit().unwrap().text, "=LEN(E2)");
    assert!(page.press("Escape", Focus::Editor));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(
        (2..=7)
            .map(|column| page.shown(page.at(2, column)))
            .collect::<Vec<_>>(),
        ["left", "4", "middle", "end", "", ""],
    );
    assert_eq!(page.session.stamp().unwrap().model.0, base.0 + 2);
}

fn author_insert_range_cells(page: &Page, entries: &[(u32, u32, &str)]) {
    for &(row, column, input) in entries {
        let cell = page.at(row, column);
        page.session.select_cell(cell);
        page.settle();
        page.session.begin_edit(cell, Some(input.into()));
        page.session.commit_edit();
        page.settle();
    }
}

fn submit_insert_range(
    page: &Page,
    source: calc_skin::grid::Area,
    destination: calc_skin::grid::Area,
    shift: calc_skin::InsertShift,
    copy: bool,
) -> calc_skin::Revision {
    use calc_skin::SourceRef;
    use dna_kit::{Invocation, commands::CommandId};

    let session = page.session;
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells {
        sheet: page.sheet,
        areas: vec![source],
    };
    selection.active = Some(source.0);
    session.select(selection);
    page.settle();
    let before = session.stamp().unwrap().model;
    session
        .run(&Invocation {
            command: CommandId::new("grid.insert-range"),
            args: serde_json::json!({ "to": destination, "shift": shift, "copy": copy }),
        })
        .unwrap();
    page.settle();
    before
}

/// Native-only: sends Alt+Shift+Right and Alt+Shift+Left to the real worksheet service.
#[test]
fn classic_alt_shift_arrows_group_and_ungroup_whole_rows_and_columns() {
    use calc_skin::{OutlineBand, Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    let select = |first: Key, last: Key| {
        session.select(Selection {
            seq: 0,
            target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, last)] },
            active: Some(first),
            grouped: Vec::new(),
            item: None,
        });
        page.settle();
    };
    let groups = || match session.read(geometry) {
        Live::Ready(answer) => (answer.body.row_groups, answer.body.column_groups),
        _ => panic!("the geometry is not ready"),
    };
    let band = |first, last, summary| OutlineBand { first, last, level: 1, summary, collapsed: false };

    select(page.at(2, 1), page.at(3, 16_384));
    assert!(page.press("Alt+Shift+ArrowRight", Focus::Stage));
    assert_eq!(groups(), (vec![band(2, 3, 4)], Vec::new()));
    select(page.at(1, 2), page.at(1_048_576, 2));
    assert!(page.press("Alt+Shift+ArrowRight", Focus::Stage));
    assert_eq!(groups().1, vec![band(2, 2, 3)]);
    let revision = session.stamp().unwrap().model;
    // A cell range opens Excel's Rows or Columns question and writes nothing yet.
    select(page.at(5, 2), page.at(6, 3));
    assert!(page.press("Alt+Shift+ArrowRight", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model, revision);
    assert!(dna_kit::dialog::close(session));
    assert_eq!(groups().0, vec![band(2, 3, 4)]);
    select(page.at(2, 1), page.at(3, 16_384));
    assert!(page.press("Alt+Shift+ArrowLeft", Focus::Stage));
    assert_eq!(groups().0, Vec::new());
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(groups().0, vec![band(2, 3, 4)]);
}

/// Native-only: walks the Data tab key tips for Group, Hide Detail, Show Detail and Ungroup.
#[test]
fn classic_data_tab_key_tips_group_collapse_expand_and_ungroup_rows() {
    use calc_skin::{Selection, SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    let geometry = session.watch(query::Geometry { sheet: page.sheet });
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(page.at(2, 1), page.at(3, 16_384))] },
        active: Some(page.at(2, 1)),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let state = || match session.read(geometry) {
        Live::Ready(answer) => (
            answer.body.row_groups.first().map(|group| group.collapsed),
            answer.body.rows.iter().any(|&(row, _, hidden)| row == 2 && hidden),
        ),
        _ => panic!("the geometry is not ready"),
    };
    for (keys, expected) in [
        (["F10", "a", "g", "g"].as_slice(), (Some(false), false)),
        (["F10", "a", "h"].as_slice(), (Some(true), true)),
        (["F10", "a", "j"].as_slice(), (Some(false), false)),
        (["F10", "a", "u", "u"].as_slice(), (None, false)),
    ] {
        for key in keys {
            assert!(page.press(key, Focus::Stage), "{keys:?}");
        }
        assert_eq!(state(), expected, "{keys:?}");
    }
}

/// Native-only: drives Shift+F11 through the shell and a real workbook session.
#[test]
fn classic_shift_f11_inserts_a_worksheet_before_the_active_one() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(1, 1));
    page.settle();
    let before = session.summary().unwrap().sheets.len();
    assert!(page.press("Shift+F11", Focus::Stage));
    page.settle();
    let sheets = session.summary().unwrap().sheets;
    assert_eq!(sheets.len(), before + 1);
    assert_eq!(sheets[1].sheet, page.sheet, "the original worksheet moved one place right");
    assert_ne!(sheets[0].sheet, page.sheet);
    assert_eq!(session.active_sheet(), Some(sheets[0].sheet));
}

/// Native-only: Ctrl+Shift+End and Ctrl+Shift+Home extend the selection from its active cell to the worksheet boundary.
#[test]
fn classic_ctrl_shift_end_and_home_extend_to_the_worksheet_boundaries() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for at in [page.at(1, 1), page.at(1, 5), page.at(5, 2)] {
        session.begin_edit(at, Some("1".into()));
        session.commit_edit();
        page.settle();
    }
    let before = session.stamp().unwrap().model;
    let selected = || match session.selection().map(|selection| selection.target) {
        Some(SourceRef::Cells { areas, .. }) => areas,
        other => panic!("cells expected, saw {other:?}"),
    };
    session.select_cell(page.at(2, 2));
    page.settle();
    assert!(page.press("Ctrl+Shift+End", Focus::Stage));
    assert_eq!(selected(), vec![Area(page.at(2, 2), page.at(5, 5))]);
    assert_eq!(session.active(), Some(page.at(2, 2)));
    session.select_cell(page.at(4, 3));
    page.settle();
    assert!(page.press("Ctrl+Shift+Home", Focus::Stage));
    assert_eq!(selected(), vec![Area(page.at(1, 1), page.at(4, 3))]);
    assert_eq!(session.active(), Some(page.at(4, 3)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: Ctrl+Shift+* selects the current region around the active cell, even inside a larger sheet.
#[test]
fn classic_ctrl_shift_asterisk_selects_the_current_region() {
    use calc_skin::{SourceRef, grid::Area};

    let page = Page::open();
    let session = page.session;
    for at in [page.at(2, 2), page.at(2, 3), page.at(3, 2), page.at(3, 3), page.at(8, 8)] {
        session.begin_edit(at, Some("1".into()));
        session.commit_edit();
        page.settle();
    }
    let before = session.stamp().unwrap().model;
    session.select_cell(page.at(3, 2));
    page.settle();
    assert!(page.press("Ctrl+Shift+*", Focus::Stage));
    page.settle();
    let Some(SourceRef::Cells { areas, .. }) = session.selection().map(|selection| selection.target) else {
        panic!("cells expected");
    };
    assert_eq!(areas, vec![Area(page.at(2, 2), page.at(3, 3))]);
    assert_eq!(session.active(), Some(page.at(3, 2)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: runs the complete Classic shell with its in-process workbook worker.
#[test]
fn classic_grouped_tabs_enter_clear_and_undo_both_sheets() {
    let page = Page::open();
    let session = page.session;
    session.select_cell(page.at(1, 1));
    page.settle();
    assert!(page.press("Shift+F11", Focus::Stage));
    page.settle();
    let tabs = session.summary().unwrap().sheets;
    let new = tabs[0].sheet;
    let original = page.sheet;
    let at = |sheet: Sheet| Key(sheet.0, sheet.1, 2, 2);
    session.select_cell(at(new));
    page.settle();
    session.group_worksheets(vec![new, original]);
    session.select_cell(at(new));
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, [new, original]);
    let before = session.stamp().unwrap().model;
    session.begin_edit(at(new), Some("=6*7".into()));
    session.commit_edit();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(session.selection().unwrap().grouped, [new, original]);
    let read = |sheet| page.shown(at(sheet));
    for sheet in [new, original] {
        assert_eq!(read(sheet), "42");
    }
    assert!(page.press("Delete", Focus::Stage));
    page.settle();
    for sheet in [new, original] {
        assert_eq!(read(sheet), "");
    }
    assert!(page.press("Ctrl+Z", Focus::Stage));
    page.settle();
    for sheet in [new, original] {
        assert_eq!(read(sheet), "42");
    }
    assert!(page.press("Ctrl+Z", Focus::Stage));
    page.settle();
    for sheet in [new, original] {
        assert_eq!(read(sheet), "");
    }

    use calc_skin::{Selection, SourceRef, grid::Area};
    let end = |sheet: Sheet| Key(sheet.0, sheet.1, 3, 2);
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: new, areas: vec![Area(at(new), end(new))] },
        active: Some(at(new)),
        grouped: Vec::new(),
        item: None,
    });
    page.settle();
    let before = session.stamp().unwrap().model;
    session.edit_text("=ROW(A2)".into());
    assert!(page.press("Ctrl+Enter", Focus::Editor));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    for sheet in [new, original] {
        assert_eq!(read(sheet), "2");
        assert_eq!(page.shown(end(sheet)), "3");
    }
    assert!(page.press("Ctrl+Z", Focus::Stage));
    for sheet in [new, original] {
        assert_eq!(read(sheet), "");
        assert_eq!(page.shown(end(sheet)), "");
    }

    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+b", Focus::Stage));
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    for sheet in [new, original] {
        assert_eq!(page::format_of(&page, Area(at(sheet), end(sheet))).common.bold, Some(true));
    }
    assert!(page.press("Ctrl+Z", Focus::Stage));
    for sheet in [new, original] {
        assert_eq!(page::format_of(&page, Area(at(sheet), end(sheet))).common.bold, Some(false));
    }

    let before = session.stamp().unwrap().model;
    session.group_worksheets(vec![new, new]);
    page.settle();
    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::Excel { .. })));
    assert_eq!(session.selection().unwrap().grouped, [new, original]);
    session.group_worksheets(Vec::new());
    page.settle();
    assert!(session.selection().unwrap().grouped.is_empty());
    assert_eq!(session.active(), Some(at(new)));
    assert_eq!(session.stamp().unwrap().model, before);
}

/// Native-only: runs the Classic shell with a protected workbook and its in-process worker.
#[test]
fn classic_grouped_format_checks_the_other_sheet_before_changing_either() {
    use calc_skin::grid::Area;

    let page = Page::open();
    let session = page.session;
    let bytes = page.host.with_session(SelectionCause::Open, |book| save_protected(book, page.sheet.id()));
    session.open("Protected.xlsx".into(), bytes);
    page.settle();
    let protected = session.summary().unwrap().sheets[0].sheet;
    assert!(page.press("Shift+F11", Focus::Stage));
    let new = session.summary().unwrap().sheets[0].sheet;
    assert_ne!(new, protected);
    let at = |sheet: Sheet| Key(sheet.0, sheet.1, 2, 2);
    session.select_cell(at(new));
    session.group_worksheets(vec![new, protected]);
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, [new, protected]);
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+b", Focus::Stage));
    assert!(matches!(session.last_refusal(),
        Some(calc_skin::Refusal::Excel { reason }) if reason.contains("protected")));
    assert_eq!(session.stamp().unwrap().model, before);
    for sheet in [new, protected] {
        assert_eq!(page::format_of(&page, Area(at(sheet), at(sheet))).common.bold, Some(false));
    }
    assert!(page.press("Ctrl+Shift+&", Focus::Stage));
    assert!(matches!(session.last_refusal(),
        Some(calc_skin::Refusal::Excel { reason }) if reason.contains("protected")));
    assert_eq!(session.stamp().unwrap().model, before);
    for sheet in [new, protected] {
        let above = Key(sheet.0, sheet.1, 1, 2);
        assert_eq!(page::format_of(&page, Area(at(sheet), at(sheet))).common.borders.top, Some(calc_skin::EdgeStroke::NONE));
        assert_eq!(page::format_of(&page, Area(above, above)).common.borders.bottom, Some(calc_skin::EdgeStroke::NONE));
    }
    let paste = dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new(dna_kit::paste_special::PASTE),
        args: serde_json::json!({ "system_text": "42\t=B2*2" }),
    };
    session.run(&paste).unwrap();
    page.settle();
    assert!(matches!(session.last_refusal(),
        Some(calc_skin::Refusal::Protected(calc_skin::SourceRef::Cells { sheet, .. })) if sheet == protected));
    assert_eq!(session.stamp().unwrap().model, before);
    for sheet in [new, protected] {
        assert_eq!(page.shown(at(sheet)), "");
        assert_eq!(page.shown(Key(sheet.0, sheet.1, 2, 3)), "");
    }
    // A real internal copy checks the expanded destination on the inactive sheet too.
    session.group_worksheets(Vec::new());
    page.settle();
    let source = Key(new.0, new.1, 1, 1);
    session.select_cell(source);
    page.settle();
    session.begin_edit(source, Some("31".into()));
    session.commit_edit();
    page.settle();
    session.select_cell(source);
    page.settle();
    assert!(page.press("Ctrl+C", Focus::Stage));
    session.select_cell(at(new));
    session.group_worksheets(vec![new, protected]);
    page.settle();
    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+V", Focus::Stage));
    assert!(matches!(session.last_refusal(),
        Some(calc_skin::Refusal::Excel { reason }) if reason.contains("protected")), "{:?}", session.last_refusal());
    assert_eq!(session.stamp().unwrap().model, before);
    assert_eq!(page.shown(source), "31");
    for sheet in [new, protected] {
        assert_eq!(page.shown(at(sheet)), "");
    }
}

/// Native-only: joins the page core to a real workbook host by packets.
#[test]
fn dc_yxxe8__a_host_prompt_crosses_to_the_page_during_a_commit_and_its_answer_resumes_the_caller_once() {
    use calc_skin::{MsgBoxButtons, Prompt, SurfaceAnswer, SurfaceBody, SurfaceFault, SurfaceOwner};
    use calc_skin_host::{SurfaceOutcome, SurfaceSpec};
    let page = Page::open();
    let session = page.session;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let ask = |text: &str| {
        let seen = outcomes.clone();
        let spec = SurfaceSpec {
            connection: None,
            parent: None,
            owner: SurfaceOwner::Macro { procedure: "Module1.Ask".into() },
            modal: true,
            body: SurfaceBody::Prompt(Prompt::MsgBox {
                title: None,
                text: text.into(),
                buttons: MsgBoxButtons::YesNo,
                icon: None,
                default_button: 1,
                help: None,
            }),
        };
        page.host.open_surface(spec, move |outcome| seen.borrow_mut().push(outcome)).unwrap()
    };

    // The page has sent a commit and its reply has not come back. The host asks, and the page is told.
    session.begin_edit(page.at(1, 1), Some("12".into()));
    session.commit_edit();
    assert!(!page.sent.borrow().is_empty(), "the commit is on its way");
    let id = ask("Reorder?");
    for packet in page.port.next_packets().unwrap() {
        session.deliver(packet);
    }
    let shown = session.top_modal_surface().expect("the prompt is open on the page");
    assert_eq!((shown.id, session.surfaces().len()), (id, 1));
    assert!(matches!(session.take_surface_messages()[..], [calc_skin::SurfaceMessage::Open(_)]));

    let replies = Rc::new(RefCell::new(Vec::new()));
    let answer = |button| {
        let seen = replies.clone();
        session.answer_surface(id, SurfaceAnswer::Button(button), move |result| seen.borrow_mut().push(result));
    };
    answer(6);
    page.settle();
    assert_eq!(*outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Button(6))]);
    assert_eq!(*replies.borrow(), [Ok(())]);
    assert!(session.top_modal_surface().is_none());
    assert_eq!(page.shown(page.at(1, 1)), "12", "the commit landed too");

    // A second answer is refused on the page and the caller is not resumed again.
    answer(7);
    page.settle();
    assert_eq!(replies.borrow().last(), Some(&Err(calc_skin::Refusal::SurfaceRefused { id, why: SurfaceFault::Unknown })));
    assert_eq!(outcomes.borrow().len(), 1);

    // The host withdraws a prompt: the page stops showing it.
    let withdrawn = ask("Still there?");
    page.settle();
    assert_eq!(session.top_modal_surface().map(|surface| surface.id), Some(withdrawn));
    assert!(page.host.end_surface(withdrawn, calc_skin::SurfaceEnd::Cancelled));
    page.settle();
    assert!(session.surfaces().is_empty());
    assert_eq!(outcomes.borrow().last(), Some(&SurfaceOutcome::Ended(calc_skin::SurfaceEnd::Cancelled)));
}

fn command_state(page: &Page, id: &'static str) -> dna_kit::commands::CommandState {
    page.session.command_state(&dna_kit::commands::CommandId::new(id)).unwrap()
}

/// Native-only: joins the page core to a real workbook host by packets.
#[test]
fn dc_28yxi__every_surface_reads_one_command_state_for_the_selection() {
    use dna_kit::commands::{Reading, StateValue};
    let page = Page::open();
    let session = page.session;
    let (a1, b1, a2) = (page.at(1, 1), page.at(1, 2), page.at(2, 1));

    // A1 is made bold. The first reading for a selection is pending, never "not bold".
    session.select_cell(a1);
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Pending);
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(false));
    assert!(page.press("Ctrl+B", Focus::Stage));
    let bold = command_state(&page, "grid.bold");
    assert_eq!((bold.checked.clone(), bold.enabled, bold.reason.clone()), (Reading::Known(true), true, None));
    assert_eq!((bold.stamp, bold.selection_seq), (session.stamp(), session.selection().unwrap().seq));

    // A plain cell, and a range of both.
    session.select_cell(b1);
    page.settle();
    command_state(&page, "grid.bold");
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(false));
    session.select_cell(a1);
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    command_state(&page, "grid.bold");
    page.settle();
    // Excel's Bold follows the active cell on a mixed selection: A1 is active and bold, so it reads pressed, and
    // one press clears bold on both cells.
    let mixed = command_state(&page, "grid.bold");
    assert_eq!((mixed.checked, mixed.enabled), (Reading::Known(true), true));
    let bold_of = |at: Key| page::format_of(&page, calc_skin::grid::Area(at, at)).common.bold;
    assert!(page.press("Ctrl+B", Focus::Stage));
    page.settle();
    assert_eq!((bold_of(a1), bold_of(b1)), (Some(false), Some(false)));
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!((bold_of(a1), bold_of(b1)), (Some(true), Some(false)));
    // With the plain cell active the button reads unpressed and one press makes both bold.
    session.select_cell(b1);
    page.settle();
    assert!(page.press("Shift+ArrowLeft", Focus::Stage));
    assert_eq!(session.active(), Some(b1));
    command_state(&page, "grid.bold");
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(false));
    assert!(page.press("Ctrl+B", Focus::Stage));
    page.settle();
    assert_eq!((bold_of(a1), bold_of(b1)), (Some(true), Some(true)));
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!((bold_of(a1), bold_of(b1)), (Some(true), Some(false)));
    // Italic does the same: with A1 italic and the plain B1 active, it reads unpressed and one press makes both
    // italic.
    let italic_of = |at: Key| page::format_of(&page, calc_skin::grid::Area(at, at)).common.italic;
    session.select_cell(a1);
    page.settle();
    assert!(page.press("Ctrl+I", Focus::Stage));
    page.settle();
    session.select_cell(b1);
    page.settle();
    assert!(page.press("Shift+ArrowLeft", Focus::Stage));
    command_state(&page, "grid.italic");
    page.settle();
    assert_eq!((italic_of(a1), italic_of(b1)), (Some(true), Some(false)));
    assert_eq!(command_state(&page, "grid.italic").checked, Reading::Known(false));
    assert!(page.press("Ctrl+I", Focus::Stage));
    page.settle();
    assert_eq!((italic_of(a1), italic_of(b1)), (Some(true), Some(true)));
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!((italic_of(a1), italic_of(b1)), (Some(false), Some(false)));
    session.select_cell(a1);
    page.settle();
    assert!(page.press("Shift+ArrowRight", Focus::Stage));
    command_state(&page, "grid.bold");
    page.settle();
    // Every command bound to the same selection reads from the same answer, and a second reader agrees.
    assert_eq!(command_state(&page, "grid.italic").checked, Reading::Known(false));
    assert_eq!(command_state(&page, "grid.format-general").checked, Reading::Known(true));
    assert_eq!(command_state(&page, "grid.format-percentage").checked, Reading::Known(false));
    assert_eq!(command_state(&page, "grid.bold"), command_state(&page, "grid.bold"));

    // Move before a delayed reply: the answer for the bold cell arrives after the selection left it.
    session.select_cell(a1);
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Pending);
    let late: Vec<Packet> = std::iter::from_fn(|| page.sent.borrow_mut().pop_front()).map(|packet| page.port.handle(packet)).collect();
    assert!(!late.is_empty());
    session.select_cell(a2);
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Pending);
    for packet in late {
        session.deliver(packet);
    }
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Pending, "A1's answer says nothing of A2");
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(false));

    // Undo updates the reading without a new selection.
    session.select_cell(a1);
    page.settle();
    command_state(&page, "grid.bold");
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(true));
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(false));

    // The sheet's view settings: gridlines, freeze and zoom.
    assert_eq!(command_state(&page, "grid.toggle-gridlines").checked, Reading::Known(true));
    assert_eq!(command_state(&page, "grid.freeze-panes").checked, Reading::Known(false));
    assert_eq!(command_state(&page, "grid.zoom-in").value, Reading::Known(StateValue::Number(100.0)));
    assert_eq!(command_state(&page, "grid.toggle-headings").checked, Reading::Known(true));
    assert_eq!(command_state(&page, "shell.show-formula-bar").checked, Reading::Known(true));
    session.command("shell.show-formula-bar").unwrap();
    assert_eq!(command_state(&page, "shell.show-formula-bar").checked, Reading::Known(false));
    session.command("grid.toggle-gridlines").unwrap();
    session.command("grid.toggle-headings").unwrap();
    session.command("grid.zoom-in").unwrap();
    session.select_cell(page.at(3, 2));
    page.settle();
    session.command("grid.freeze-panes").unwrap();
    page.settle();
    assert_eq!(command_state(&page, "grid.toggle-gridlines").checked, Reading::Known(false));
    assert_eq!(command_state(&page, "grid.toggle-headings").checked, Reading::Known(false));
    assert_eq!(command_state(&page, "grid.freeze-panes").checked, Reading::Known(true));
    assert_eq!(command_state(&page, "grid.zoom-in").value, Reading::Known(StateValue::Number(125.0)));

    // While a draft is open the command is not available, and says so.
    session.begin_edit(page.at(3, 2), Some("1".into()));
    let editing = command_state(&page, "grid.bold");
    assert_eq!((editing.enabled, editing.reason.as_deref()), (false, Some("The command is not available here.")));
    // A command without a binding has no checked state; an unknown command has no state.
    assert_eq!(command_state(&page, "grid.select-all").checked, Reading::Unsupported);
    assert!(session.command_state(&dna_kit::commands::CommandId::new("grid.no-such")).is_none());
}

/// Native-only: opens a protected scratch workbook on a real workbook host.
#[test]
fn dc_28yxi__a_protected_format_is_refused_from_a_key_a_sequence_and_the_host() {
    use calc_skin::{WorkbookPort, grid::Area, query::Query};
    use dna_kit::commands::Reading;
    let page = Page::open();
    let session = page.session;
    let bytes = page.host.with_session(SelectionCause::Open, |book| {
        let sheet = page.sheet.id();
        save_protected(book, sheet)
    });
    session.open("Protected.xlsx".into(), bytes);
    page.settle();
    let at = session.active().unwrap();
    let before = session.stamp().unwrap().model;
    let refused_as_protected = |page: &Page| match page.session.last_refusal() {
        Some(calc_skin::Refusal::Protected(_)) => true,
        Some(calc_skin::Refusal::Excel { reason } | calc_skin::Refusal::Invalid { reason }) => reason.contains("protected"),
        _ => false,
    };

    // No surface has asked for the state yet, so the page does not know: the key goes to the host, which refuses.
    assert!(page.press("Ctrl+B", Focus::Stage));
    assert!(refused_as_protected(&page), "{:?}", session.last_refusal());
    assert_eq!(session.stamp().unwrap().model, before);

    // The host's own answer for the selection.
    let request = query::EditPermissionsFor { areas: vec![Area(at, at)], active: at };
    let permissions = query::EditPermissionsFor::decode(page.port.ask(request.request(), dna_kit::PAGE_BUDGET).unwrap()).unwrap().body;
    assert_eq!(permissions, calc_skin::EditPermissions { read_only: false, protected: true, entry: false, format: false });

    // Once a surface shows the state, the command is greyed with the reason, and still reads the format.
    command_state(&page, "grid.bold");
    page.settle();
    let bold = command_state(&page, "grid.bold");
    assert_eq!((bold.enabled, bold.reason.as_deref(), bold.checked), (false, Some("The cells are protected."), Reading::Known(false)));
    // A view setting is not a cell format.
    assert!(command_state(&page, "grid.zoom-in").enabled);

    // The key and a skin's sequence meet the same answer at dispatch, and nothing reaches the host.
    session.refuse(calc_skin::Refusal::Invalid { reason: "cleared".into() });
    assert!(page.sent.borrow().is_empty());
    assert!(page.press("Ctrl+B", Focus::Stage));
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::Invalid { reason: "The cells are protected.".into() }));
    try_on(&page, &serde_json::json!({
        "schema": "dna.skin/1", "id": "audit", "name": "Audit",
        "theme": { "base": "cockpit-light", "density": "working" },
        "commands": [{ "id": "skin.embolden", "label": "Embolden", "steps": [["grid.bold", null]] }],
    }));
    make_view(&page);
    assert_eq!(
        session.command(own("custom.audit", "skin.embolden")),
        Err(CommandError::Refused("The cells are protected.".into()))
    );
    page.settle();
    assert_eq!(session.stamp().unwrap().model, before);

    // An unprotected workbook's answer, for contrast.
    let open = Page::open();
    let at = open.session.active().unwrap();
    let request = query::EditPermissionsFor { areas: vec![Area(at, at)], active: at };
    let permissions = query::EditPermissionsFor::decode(open.port.ask(request.request(), dna_kit::PAGE_BUDGET).unwrap()).unwrap().body;
    assert_eq!(permissions, calc_skin::EditPermissions { read_only: false, protected: false, entry: true, format: true });
}

/// Native-only: reads the table of a page core with every shell, view and tool registration made.
#[test]
fn dc_oqro6__the_exported_table_is_the_running_table_and_holds_no_workbook_value() {
    use dna_kit::commands::{Args, CommandId, CommandSpec, Reading, Scope, When};
    let page = Page::open();
    let session = page.session;
    let export = || dna_shell::workbook::command_probe(session);
    let ids = |export: &serde_json::Value| -> Vec<String> {
        export["commands"].as_array().unwrap().iter().map(|command| command["id"].as_str().unwrap().to_owned()).collect()
    };
    let first = export();
    let listed = ids(&first);
    assert_eq!(first["schema"], "dna.commands/1");
    assert!(listed.len() > 200, "{} commands", listed.len());
    // Each registered ID once, in order, and each is a command the session can report on.
    assert!(listed.windows(2).all(|pair| pair[0] < pair[1]));
    for id in &listed {
        assert!(session.command_state(&CommandId::from(id.as_str())).is_some(), "{id}");
    }
    let states = dna_shell::workbook::command_state_probe(session);
    assert_eq!(states.as_array().unwrap().iter().map(|entry| entry["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>(), listed);
    let find = |export: &serde_json::Value, id: &str| {
        export["commands"].as_array().unwrap().iter().find(|command| command["id"] == id).cloned().unwrap_or_else(|| panic!("{id} is listed"))
    };
    // A shell command, a view switch, a view's command and parameterized ones; none says it takes what it does not.
    const MACRO: &str = dna_kit::page::REVIEW_MACRO;
    for id in ["edit.undo", "view.classic", "grid.bold", "grid.fill-handle", MACRO] {
        find(&first, id);
    }
    assert_eq!(find(&first, "grid.bold")["args_schema"], serde_json::Value::Null);
    assert_eq!(find(&first, "grid.fill-handle")["args_schema"], serde_json::json!({}));
    assert_eq!(find(&first, MACRO)["args_schema"], serde_json::json!({ "type": ["null", "string"] }));
    let bold = find(&first, "grid.bold");
    assert_eq!((bold["state_binding"].as_str(), bold["scope"].as_str()), (Some("bold"), Some("built-in")));
    assert!(bold["chords"].as_array().unwrap().iter().any(|chord| chord["chord"] == "Ctrl+B"), "{bold}");

    // The static table says nothing of the workbook: a draft, an entry and a format leave it as it was, and
    // the commands a draft disables are still listed.
    session.begin_edit(page.at(1, 1), Some("secret 4711".into()));
    assert_eq!(export(), first);
    assert!(!session.command_state(&CommandId::new("grid.bold")).unwrap().enabled);
    session.commit_edit();
    page.settle();
    session.select_cell(page.at(1, 1));
    page.settle();
    assert_eq!(export(), first);
    assert!(!first.to_string().contains("4711"));

    // Bold is found from its Office ID, and one valid invocation toggles once.
    let bold = session.command_for_office("Bold").unwrap();
    assert_eq!(bold.as_str(), "grid.bold");
    let before = session.stamp().unwrap().model;
    session.run(&dna_kit::Invocation::of(bold.clone())).unwrap();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    session.command_state(&bold);
    page.settle();
    assert_eq!(session.command_state(&bold).unwrap().checked, Reading::Known(true));
    // Bad arguments fail where the person sees it, and nothing runs.
    let after = session.stamp().unwrap().model;
    let refused = session.run(&dna_kit::Invocation { command: bold.clone(), args: serde_json::json!({ "on": true }) });
    assert_eq!(refused, Err(CommandError::BadArguments(bold.clone(), "it takes no arguments".into())));
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::Invalid { reason: "Bold was not run: it takes no arguments.".into() }));
    let trail = CommandId::new("proposal.trail");
    {
        let refused = session.run(&dna_kit::Invocation { command: trail.clone(), args: serde_json::json!("on") });
        assert_eq!(refused, Err(CommandError::BadArguments(trail, "arguments must be boolean".into())));
    }
    page.settle();
    assert_eq!(session.stamp().unwrap().model, after);

    // A skin's sequence and a provider's contribution are listed as temporary, and go when their owner does.
    let manifest: calc_skin::SkinManifest = serde_json::from_value(serde_json::json!({
        "schema": "dna.skin/1", "id": "audit", "name": "Audit",
        "theme": { "base": "cockpit-light", "density": "working" },
        "commands": [{ "id": "skin.embolden", "label": "Embolden", "steps": [["grid.bold", null]] }],
    }))
    .unwrap();
    session.set_skin_layer(Some(&manifest)).unwrap();
    let mut contributed = CommandSpec {
        id: CommandId::new("acme.refresh"),
        label: "Refresh prices".into(),
        enabled: When::ALWAYS,
        state: None,
        about: Default::default(),
    }
    .args(Args::Any);
    contributed.about.scope = Scope::Contribution("acme.addin".into());
    session.register(contributed, |_| Ok(()));
    let with = export();
    assert_eq!(ids(&with).len(), listed.len() + 2);
    let (sequence, refresh) = (find(&with, "skin.embolden"), find(&with, "acme.refresh"));
    assert_eq!((sequence["scope"].as_str(), sequence["temporary"].as_bool()), (Some("skin"), Some(true)));
    assert_eq!((refresh["scope"].as_str(), refresh["temporary"].as_bool()), (Some("contribution:acme.addin"), Some(true)));
    assert_eq!(session.remove_contributed_commands("acme.addin"), 1);
    session.set_skin_layer(None).unwrap();
    assert_eq!(export(), first);
}

/// Native-only: opens a protected scratch workbook on a real workbook host.
#[test]
fn dc_28yxi__a_protected_sheet_that_allows_formatting_cells_takes_a_format_on_locked_cells() {
    use calc_skin::{WorkbookPort, grid::Area, query::Query};
    use dna_kit::commands::Reading;
    let page = Page::open();
    let session = page.session;
    let mut allow = [false; 11];
    allow[0] = true;
    let bytes = page.host.with_session(SelectionCause::Open, |book| save_protected_allowing(book, page.sheet.id(), allow));
    session.open("Protected, formats allowed.xlsx".into(), bytes);
    page.settle();
    let at = session.active().unwrap();
    // Excel 16.0.20625 (dc-28yxi): formats are allowed on locked cells; typing into them is not.
    let request = query::EditPermissionsFor { areas: vec![Area(at, at)], active: at };
    let permissions = query::EditPermissionsFor::decode(page.port.ask(request.request(), dna_kit::PAGE_BUDGET).unwrap()).unwrap().body;
    assert_eq!(permissions, calc_skin::EditPermissions { read_only: false, protected: true, entry: false, format: true });
    command_state(&page, "grid.bold");
    page.settle();
    let bold = command_state(&page, "grid.bold");
    assert_eq!((bold.enabled, bold.reason, bold.checked), (true, None, Reading::Known(false)));

    let before = session.stamp().unwrap().model;
    assert!(page.press("Ctrl+B", Focus::Stage));
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1, "{:?}", session.last_refusal());
    assert_eq!(page::format_of(&page, Area(at, at)).common.bold, Some(true));
    assert_eq!(command_state(&page, "grid.bold").checked, Reading::Known(true));
    // The contents are still protected.
    session.begin_edit(at, Some("1".into()));
    session.commit_edit();
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before.0 + 1);
    assert_eq!(page.shown(at), "");
}

/// Native-only: it runs the page against a real host session.
#[test]
fn dc_y5w7h__the_page_refuses_a_document_with_the_command_lines_words_and_checks_its_commands() {
    let page = Page::open();
    let bound = serde_json::json!({"anchor": "00000000-0000-0000-0000-000000000001", "address": "Sheet1!B3"});
    let check = |root: serde_json::Value| {
        let document = serde_json::from_value(serde_json::json!({
            "schema": "dna.page/1", "title": "Loan", "root": {"kind": "stack", "children": [root]}
        }))
        .expect("a page");
        page.session.validate_page(&document)
    };
    // The same words `dnacalc skin validate` prints for these documents (apps/dnacalc/tests/cli.rs).
    assert_eq!(
        check(serde_json::json!({"kind": "part", "id": "rate", "component": "input",
            "bind": {"value": bound, "rows": bound}})),
        Err("root.children[0].bind.rows · Page part rate · input has no rows binding".into())
    );
    assert_eq!(
        check(serde_json::json!({"kind": "part", "id": "rate", "component": "input",
            "bind": {"value": bound}, "props": {"colour": "red"}})),
        Err("root.children[0].props.colour · Page part rate · input has no colour property".into())
    );
    assert_eq!(
        check(serde_json::json!({"kind": "part", "id": "rate", "component": "gauge"})),
        Err("root.children[0].component · Page part rate names the unknown component gauge".into())
    );
    // Every block that belongs in a page mounts here: its commands are in the running table and take the
    // arguments its example supplies. A panel, a page and a dialog belong to a layout, and a page refuses them.
    let (inside, around): (Vec<_>, Vec<_>) =
        page.session.blocks().iter().cloned().partition(|spec| spec.regions.contains(&Region::Page));
    for spec in around {
        assert!(check(spec.example.clone()).is_err_and(|refusal| refusal.contains("cannot be placed here")), "{}", spec.id);
    }
    for spec in inside {
        assert_eq!(check(spec.example.clone()), Ok(()), "{}", spec.id);
    }
}

/// Native-only: it runs the page against a real host session.
#[test]
fn dc_p3yx5__the_name_box_and_formula_bar_are_blocks_and_entry_needs_neither() {
    let page = Page::open();
    let session = page.session;
    let blocks = session.blocks();
    let [name, bar] = dna_shell::workbook::bridge::block_specs();
    assert_eq!(blocks.get("name-box"), Some(&name));
    assert_eq!(blocks.get("formula-bar"), Some(&bar));
    let check = |children: serde_json::Value| {
        let document = serde_json::from_value(serde_json::json!({
            "schema": "dna.page/1", "title": "Bridge", "root": {"kind": "row", "children": children}
        }))
        .expect("a page");
        session.validate_page(&document)
    };
    // Both sit on a page with the worksheet; the bar's toggle command is in the running table.
    assert_eq!(
        check(serde_json::json!([
            {"kind": "part", "id": "name", "component": "name-box"},
            {"kind": "part", "id": "bar", "component": "formula-bar"},
            {"kind": "part", "id": "sheet", "component": "grid"},
        ])),
        Ok(())
    );
    // The session has one entry field outside the cell.
    assert_eq!(
        check(serde_json::json!([
            {"kind": "part", "id": "bar", "component": "formula-bar"},
            {"kind": "part", "id": "again", "component": "formula-bar"},
        ])),
        Err("root.children[1].component · Page part again · a document takes one formula-bar".into())
    );

    // What the Name Box does is the session's: an address moves the selection.
    session.go_to("B2".into());
    page.settle();
    assert_eq!(session.active(), Some(page.at(2, 2)));
    // No bar is mounted in this harness, and a cell is still entered in place, at the caret the draft
    // holds; Escape leaves the cell as it was.
    assert!(page.press("7", Focus::Stage));
    session.edit_text("75".into());
    assert!(page.press("Enter", Focus::Editor));
    page.settle();
    assert_eq!(page.shown(page.at(2, 2)), "75");
    session.go_to("B2".into());
    page.settle();
    assert!(page.press("F2", Focus::Stage));
    session.edit_text("=B1+".into());
    assert!(page.press("Escape", Focus::Editor));
    page.settle();
    assert_eq!(page.shown(page.at(2, 2)), "75");
    assert!(!session.mode().editing());
}

/// Native-only: it runs the page against a real host session.
#[test]
fn dc_86afj__the_sheet_tabs_are_a_block_whose_commands_are_in_the_running_table() {
    let page = Page::open();
    let session = page.session;
    let spec = dna_shell::workbook::sheet_tabs::block_spec();
    assert_eq!(session.blocks().get("sheet-tabs"), Some(&spec));
    let check = |children: serde_json::Value| {
        let document = serde_json::from_value(serde_json::json!({
            "schema": "dna.page/1", "title": "Tabs", "root": {"kind": "stack", "children": children}
        }))
        .expect("a page");
        session.validate_page(&document)
    };
    // The tabs above the grid, without the New Sheet button.
    assert_eq!(
        check(serde_json::json!([
            {"kind": "part", "id": "tabs", "component": "sheet-tabs", "props": {"show_add": false}},
            {"kind": "part", "id": "sheet", "component": "grid"},
        ])),
        Ok(())
    );
    assert_eq!(
        check(serde_json::json!([
            {"kind": "part", "id": "tabs", "component": "sheet-tabs", "props": {"overflow": "scroll"}},
        ])),
        Err("root.children[0].props.overflow · Page part tabs · sheet-tabs has no overflow property".into())
    );
    assert_eq!(
        check(serde_json::json!([
            {"kind": "part", "id": "tabs", "component": "sheet-tabs"},
            {"kind": "part", "id": "more", "component": "sheet-tabs"},
        ])),
        Err("root.children[1].component · Page part more · a document takes one sheet-tabs".into())
    );
    // The two commands the block names are the ones the tabs run: + adds a sheet after the active one, and
    // Undo takes it away again.
    let sheets = || session.summary().expect("a workbook").sheets.len();
    let before = sheets();
    for command in &spec.commands {
        assert!(session.command_descriptors().iter().any(|known| known.id == command.id), "{}", command.id);
    }
    session.command("grid.new-worksheet").expect("a new sheet");
    page.settle();
    assert_eq!(sheets(), before + 1);
    assert!(page.press("Ctrl+Z", Focus::Stage));
    page.settle();
    assert_eq!(sheets(), before);
}

/// Native-only: it runs the page against a real host session.
#[test]
fn dc_n5uh3__a_page_with_menus_and_toolbars_is_checked_against_the_window_and_its_commands() {
    let page = Page::open();
    let session = page.session;
    let source = |second: &str| {
        serde_json::json!({
            "schema": "dna.page/1", "title": "Bars", "root": {"kind": "stack", "children": [
                {"kind": "part", "id": "main", "component": "menu-bar", "props": {"nodes": [
                    {"id": "menu.view", "kind": "menu", "label": "View", "mnemonic": "V", "children": [
                        {"id": "menu.view.bar", "kind": "button", "label": "Formula Bar", "mnemonic": "F",
                         "command": "shell.toggle-formula-bar"},
                        {"id": "menu.view.help", "kind": "button", "label": "Help", "mnemonic": second,
                         "command": "shell.help"},
                    ]},
                ]}},
                {"kind": "part", "id": "standard", "component": "toolbar", "props": {"nodes": [
                    {"id": "standard.bold", "kind": "toggle", "label": "Bold", "command": "grid.bold"},
                ]}},
                {"kind": "part", "id": "second", "component": "toolbar", "props": {"nodes": [
                    {"id": "second.bold", "kind": "toggle", "label": "Bold", "command": "grid.bold"},
                ]}},
            ]}
        })
        .to_string()
    };
    // The window knows the bar blocks; the published page blocks alone do not.
    let good = source("H");
    let validated = session.validate_declaration(&good).expect("the window's blocks include the bars");
    let dna_kit::page::Document::Page(document) = validated.document else { panic!("a page") };
    assert_eq!(session.validate_page(&document), Ok(()));
    assert_eq!(
        dna_kit::page::validate_declaration(&good).unwrap_err(),
        "root.children[0].component · Page part main names the unknown component menu-bar"
    );
    assert_eq!(
        session.validate_declaration(&source("f")).unwrap_err(),
        "root.children[0].props.nodes[0].children[1].mnemonic · Page part main · Node menu.view.help · f is not a letter of its label"
    );
    // With the running table, a node's command must be one the window has.
    let unknown = good.replace("shell.help", "shell.helm");
    let dna_kit::page::Document::Page(document) = session.validate_declaration(&unknown).unwrap().document else {
        panic!("a page")
    };
    assert_eq!(
        session.validate_page(&document),
        Err("root.children[0].props.nodes[0].children[1].command · Page part main · Node menu.view.help · command shell.helm is not available".into())
    );
}

#[path = "../../dna-skin-runtime/tests/views/mod.rs"]
mod views;

/// The command line checks a view against this list, so it must be what a full window registers.
/// Native-only: it opens the page against a real host session and reads a file.
#[test]
fn dc_dyh4q__the_command_line_knows_what_a_full_window_has_registered() {
    let page = Page::open();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../dnacalc/data/installation.json");
    let now = page.session.installed();
    if std::env::var_os("DNACALC_WRITE_INSTALLATION").is_some() {
        std::fs::write(path, now.to_json()).unwrap();
    }
    let kept = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        kept == now.to_json(),
        "apps/dnacalc/data/installation.json is not what a window registers. Write it again with \
         DNACALC_WRITE_INSTALLATION=1 cargo test -p dna-shell --test session the_command_line_knows, \
         then write the catalogue from it with cargo xtask skin-reference --write"
    );
    assert_eq!(dna_skin_runtime::view::Installed::from_json(&kept).unwrap(), now);
}

/// Native-only: it runs the Studio against a real host session.
#[test]
fn dc_dyh4q__the_studio_opens_a_view_and_a_refused_one_leaves_the_skin_on_trial_alone() {
    let page = Page::open();
    let session = page.session;
    for source in [views::LEDGER, views::PAGE_ONLY] {
        let dna_skin_runtime::skin::Document::View(view) = session.validate_declaration(source).unwrap().document else {
            panic!("a view")
        };
        let written = serde_json::to_string(&view).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&written).unwrap(), serde_json::from_str::<serde_json::Value>(source).unwrap());
        assert_eq!(dna_skin_runtime::view::parse(&written).unwrap(), *view);
    }
    let try_on = |source: &str| {
        session.run(&dna_kit::Invocation { command: "studio.try-on".into(), args: serde_json::json!(source) })
    };
    try_on(&serde_json::json!({
        "schema": "dna.skin/1", "id": "kept", "name": "Kept",
        "theme": { "base": "cockpit-dark", "density": "working" },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": [
            { "when": "mode:ready", "chord": "Ctrl+Shift+Y", "command": "grid.bold" }
        ] }
    }).to_string())
    .unwrap();
    let bold = || {
        let known = session.command_descriptors();
        known.into_iter().find(|known| known.id == "grid.bold").unwrap().chords.len()
    };
    let (view, chords) = (session.view(), bold());
    for case in views::refused() {
        case.assert(&session.validate_declaration(&case.source).unwrap_err());
        assert!(try_on(&case.source).is_err(), "{}", case.why);
        assert_eq!((session.view(), bold()), (view.clone(), chords), "{}", case.why);
    }
    for source in [views::LEDGER, views::PAGE_ONLY] {
        try_on(source).unwrap();
        assert!(session.view().0.starts_with("custom."));
        session.command("arrange.discard-suggestion").unwrap();
        assert_eq!((session.view(), bold()), (view.clone(), chords));
    }
}

/// Native-only: it runs the profile against a real host session.
#[test]
fn dc_asxai__the_key_path_the_ribbon_place_and_the_chord_reach_one_bold_and_show_one_state() {
    use dna_kit::commands::{CommandId, Reading};
    use dna_kit::ribbon::RibbonProfile;
    let page = Page::open();
    let session = page.session;
    let profile = RibbonProfile::excel();
    // Every command the profile names is registered in this window, with the arguments it supplies.
    let faults: Vec<String> = session.ribbon_faults(profile).iter().map(ToString::to_string).collect();
    assert_eq!(faults, Vec::<String>::new());
    // A definition's state binding is the command's own.
    let table = session.command_descriptors();
    for (id, def) in &profile.nodes {
        if let (Some(command), Some(state)) = (&def.command, &def.state) {
            let registered = table.iter().find(|entry| &entry.id == command).unwrap();
            assert_eq!(registered.state_binding.as_ref(), Some(state), "{id}");
        }
    }
    // The Office identifiers in the exported table are the profile's, and no others.
    let exported: std::collections::BTreeMap<String, Vec<String>> = table.iter()
        .filter(|entry| !entry.id_mso.is_empty()).map(|entry| (entry.id.clone(), entry.id_mso.clone())).collect();
    assert_eq!(exported, profile.office_ids());
    assert_eq!(session.command_for_office("Bold").map(|id| id.as_str().to_owned()), profile.command_for("Bold").map(str::to_owned));

    // The painted place of the Home group names the command the key path and the chord run.
    let (_, font) = dna_kit::command_bar::ribbon_group(None, "home-font").unwrap();
    let place = font.iter().find(|node| node.id == "h-1").unwrap();
    let bold = CommandId::from(place.command.as_deref().unwrap());
    assert_eq!(bold.as_str(), "grid.bold");
    let checked = || {
        session.command_state(&bold);
        page.settle();
        session.command_state(&bold).unwrap().checked
    };
    assert_eq!(checked(), Reading::Known(false));
    for key in ["F10", "h", "1"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(checked(), Reading::Known(true), "Alt H 1 sets Bold");
    session.run(&dna_kit::Invocation::of(bold.clone())).unwrap();
    page.settle();
    assert_eq!(checked(), Reading::Known(false), "the ribbon place clears it");
    assert!(page.press("Ctrl+b", Focus::Stage));
    assert_eq!(checked(), Reading::Known(true), "Ctrl+B sets it again");
    // Three routes, three edits, one history.
    for _ in 0..3 {
        assert!(page.press("Ctrl+z", Focus::Stage));
    }
    assert_eq!(checked(), Reading::Known(false));

    // A path that is not built says who owes it, and changes nothing.
    let before = session.stamp().unwrap().model;
    for key in ["F10", "h", "f", "i", "j"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    assert_eq!(session.stamp().unwrap().model, before);
    assert!(session.notice().contains("Justify"), "{}", session.notice());
}

/// Native-only: it counts the watches of a page built on the native test host.
#[test]
#[allow(non_snake_case)]
fn dc_asxai__command_states_cost_two_watches_only_while_a_bar_is_drawn() {
    let page = Page::open();
    let session = page.session;
    page.settle();
    let before = session.open_watches();
    // Only a bar with a command whose state follows the selection counts. The View menu has none.
    let id = dna_kit::commands::CommandId::new;
    assert!(session.command_reads_workbook(&id("grid.bold")));
    assert!(!session.command_reads_workbook(&id("view.classic")));
    assert!(!session.command_reads_workbook(&id("no.such-command")));
    // Two bars are drawn and read Bold's state: the session holds one pair of watches for both.
    session.command_states_shown();
    session.command_states_shown();
    command_state(&page, "grid.bold");
    page.settle();
    assert_eq!(session.open_watches(), before + 2);
    // One bar goes: the other still shows states.
    session.command_states_hidden();
    assert_eq!(session.open_watches(), before + 2);
    // The last one goes, as when the view changes to one without bars: the allowance is the page's again.
    session.command_states_hidden();
    assert_eq!(session.open_watches(), before);
    // A bar drawn later reads the state again.
    session.command_states_shown();
    command_state(&page, "grid.bold");
    page.settle();
    assert_eq!(command_state(&page, "grid.bold").checked, dna_kit::commands::Reading::Known(false));
    assert_eq!(session.open_watches(), before + 2);
}

/// dc-1vsn6.4 item 8. A bar is counted when it first reads a workbook state, so a command registered after the
/// bar was drawn is counted too, and the pair of watches goes when that bar goes.
/// Native-only: it counts the watches of a page built on the native test host.
#[test]
#[allow(non_snake_case)]
fn dc_1vsn6_4__a_command_registered_after_a_bar_is_drawn_is_counted_at_its_first_read() {
    use dna_kit::commands::{CommandId, CommandSpec, StateBinding, When};
    let page = Page::open();
    let session = page.session;
    page.settle();
    let before = session.open_watches();
    // The bar is drawn with one node, for a command nobody has registered yet, and one that reads nothing.
    let (late, plain) = (CommandId::new("acme.embolden"), CommandId::new("view.classic"));
    let mut counted = false;
    assert!(session.bar_reads(&late, &mut counted).is_none());
    assert!(session.bar_reads(&plain, &mut counted).is_some());
    page.settle();
    assert_eq!((counted, session.open_watches()), (false, before));
    // An extension registers the command, with a state that follows the selection.
    let spec = CommandSpec {
        id: late.clone(),
        label: "Embolden".into(),
        enabled: When::ALWAYS,
        state: Some(StateBinding::Bold),
        about: Default::default(),
    };
    session.register(spec, |_| Ok(()));
    assert!(session.bar_reads(&late, &mut counted).is_some());
    page.settle();
    assert_eq!((counted, session.open_watches()), (true, before + 2));
    // A second read counts nothing more, and a second bar shares the pair.
    session.bar_reads(&late, &mut counted);
    let mut other = false;
    session.bar_reads(&late, &mut other);
    page.settle();
    assert_eq!(session.open_watches(), before + 2);
    session.bar_gone(other);
    assert_eq!(session.open_watches(), before + 2);
    // The first bar goes: nothing is left holding the watches.
    session.bar_gone(counted);
    assert_eq!(session.open_watches(), before);
    // A bar that read no workbook state gives nothing back.
    session.bar_gone(false);
    assert_eq!(session.open_watches(), before);
}
