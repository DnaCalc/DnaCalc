//! The box that the title bar's magnifier and Alt+Q open (dc-hdmyw): where to go and how things work. Before anything is
//! typed it has what belongs to the selected cell, the places of the workbook and its settings. What is typed finds
//! commands first, then places, then help. The views are not its content: they have a menu of their own.
use calc_skin::grid::Sheet;
use calc_skin::site::{SitePage, handbook_page, handbook_pages};
use calc_skin::{CalculationMode, SheetSummary};
use dna_kit::commands::CommandId;
use dna_kit::search::{self, Found};
use dna_kit::{Invocation, Session};
use leptos::leptos_dom::helpers::request_animation_frame;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

use super::{Chrome, a1, bridge, select_sheet_start, sheet_tabs, visible_tab};

const COMMANDS: &str = "Commands";
const PLACES: &str = "Places";
const WORKBOOK: &str = "This workbook";
const HELP: &str = "Help";
/// The most of one kind that a list has beside the commands.
const FEW: usize = 4;

/// Help pages on dnacalc.com, each with the words that find it beside its title.
const GUIDES: [(&str, &str, SitePage); 6] = [
    ("What DNA Calc has that Excel does not", "new features guide help", SitePage::Help),
    ("Which view for what", "board notebook model map what-if app help", SitePage::ViewsGuide),
    ("How a board works", "kanban cards lanes help", SitePage::BoardGuide),
    ("Where DNA Calc differs from Excel", "compatibility compare help", SitePage::CompatibilityGuide),
    ("Macros and their security", "vba guarded help", SitePage::MacrosGuide),
    ("Which add-ins load where", "xll com vsto excel-dna help", SitePage::AddinsGuide),
];

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Run(Invocation),
    Sheet(Sheet),
    /// An address or a name.
    Go(String),
    Web(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    part: String,
    label: String,
    hint: Option<String>,
    keys: String,
    what: Do,
}

impl Line {
    fn new(part: &str, label: impl Into<String>, hint: &str, what: Do) -> Self {
        Self { part: part.into(), label: label.into(), hint: (!hint.is_empty()).then(|| hint.into()), keys: String::new(), what }
    }

    fn command(found: Found) -> Self {
        Self { part: COMMANDS.into(), label: found.label, hint: found.location, keys: found.keys, what: Do::Run(found.run) }
    }
}

/// The functions that `formula` calls, from left to right, in their own spelling.
fn functions(formula: &str) -> Vec<String> {
    if !formula.starts_with('=') {
        return Vec::new();
    }
    let runs = dna_kit::assist::highlight(formula).into_iter().filter(|run| run.role == dna_kit::assist::TokenRole::Function);
    runs.map(|run| run.text.clone()).collect()
}

/// What the box has before anything is typed.
fn at_hand(session: Session, sheets: &[SheetSummary], names: &[String]) -> Vec<Line> {
    let mut lines = Vec::new();
    let ready = session.search("");
    let keys = |id: &CommandId| session.chords_for(id).first().map(dna_kit::mac::shown).unwrap_or_default();
    let run = |id: &'static str| ready.iter().find(|spec| spec.id.as_str() == id).map(|spec| (keys(&spec.id), Do::Run(Invocation::of(spec.id.clone()))));
    let entry = session.active_entry().map(|entry| entry.input).unwrap_or_default();
    let function = functions(&entry).iter().find_map(|name| handbook_page(name));
    let part = match (session.active(), function) {
        (Some(at), Some(page)) => format!("Selected: {}, a formula with {}", a1(at), page.name),
        (Some(at), None) if entry.starts_with('=') => format!("Selected: {}, a formula", a1(at)),
        (Some(at), None) => format!("Selected: {}", a1(at)),
        (None, _) => "Here".into(),
    };
    if let Some(page) = function {
        lines.push(Line::new(&part, format!("{}: what it does, with examples", page.name), "Handbook", Do::Web(page.url.into())));
    }
    if entry.starts_with('=') && let Some((keys, what)) = run("explorer.dock") {
        lines.push(Line { keys, ..Line::new(&part, "Explore this formula", "", what) });
    }
    if let Some((keys, what)) = run("shell.help") {
        lines.push(Line { keys, ..Line::new(&part, "Keys that work here", "", what) });
    }
    let active = session.active_sheet();
    lines.extend(sheets.iter().filter(|sheet| Some(sheet.sheet) != active).take(FEW)
        .map(|sheet| Line::new(PLACES, sheet.name.clone(), "sheet", Do::Sheet(sheet.sheet))));
    lines.extend(names.iter().take(FEW).map(|name| Line::new(PLACES, name.clone(), "name", Do::Go(name.clone()))));
    let book = session.summary();
    let (now, other, change) = match book.as_ref().and_then(|book| book.calculation) {
        Some(CalculationMode::Manual) => ("Manual", "change to Automatic", "calc.automatic"),
        Some(CalculationMode::ExceptTables) => ("Partial", "change to Automatic", "calc.automatic"),
        _ => ("Automatic", "change to Manual", "calc.manual"),
    };
    if let Some((_, what)) = run(change) {
        lines.push(Line::new(WORKBOOK, format!("Calculation: {now}"), other, what));
    }
    if let Some(file) = book.and_then(|book| book.file_macros).filter(|file| !file.levels.is_empty())
        && let Some((_, what)) = run(dna_kit::dialogs::macro_security::OPEN)
    {
        lines.push(Line::new(WORKBOOK, format!("Macros: {}", file.runs_at().label()), "change…", what));
    }
    lines.push(Line::new(HELP, "Help pages", "dnacalc.com", Do::Web(SitePage::Help.url())));
    lines
}

/// What `text` finds: commands, then places, then help. An address or a name that is typed out comes before them all.
fn matching(text: &str, found: Vec<Found>, sheets: &[SheetSummary], names: &[String]) -> Vec<Line> {
    let text = text.trim();
    let lower = text.to_lowercase();
    let mut lines = Vec::new();
    let exact = search::exact(&found, text);
    let place = search::is_place(names, text) && exact.is_none();
    if place {
        lines.push(Line::new(PLACES, format!("Go to {text}"), "", Do::Go(text.into())));
    }
    // What is typed out is there even when many others stand before it.
    let typed_out = exact.and_then(|run| found.iter().find(|line| line.run == run).cloned());
    let mut first = search::first(found);
    if let Some(line) = typed_out.filter(|line| !first.contains(line)) {
        first.insert(0, line);
    }
    lines.extend(first.into_iter().map(Line::command));
    lines.extend(sheets.iter().filter(|sheet| sheet.name.to_lowercase().contains(&lower)).take(FEW)
        .map(|sheet| Line::new(PLACES, sheet.name.clone(), "sheet", Do::Sheet(sheet.sheet))));
    lines.extend(names.iter().filter(|name| name.to_lowercase().contains(&lower) && !(place && name.to_lowercase() == lower)).take(FEW)
        .map(|name| Line::new(PLACES, name.clone(), "name", Do::Go(name.clone()))));
    let functions = handbook_pages().filter(|page| lower.len() > 1 && page.name.to_lowercase().starts_with(&lower));
    lines.extend(functions.take(FEW).map(|page| Line::new(HELP, format!("{}: what it does, with examples", page.name), "Handbook", Do::Web(page.url.into()))));
    let words: Vec<_> = lower.split_whitespace().collect();
    lines.extend(GUIDES.iter().filter(|(title, more, _)| {
        let all = format!("{} {more}", title.to_lowercase());
        words.iter().all(|word| all.contains(word))
    }).map(|(title, _, page)| Line::new(HELP, *title, "dnacalc.com", Do::Web(page.url()))));
    lines
}

/// The line that Enter runs before the person moves to another.
fn first_mark(lines: &[Line], text: &str) -> Option<usize> {
    let text = text.trim();
    let typed_out = || lines.iter().position(|line| match &line.what {
        Do::Run(run) => line.label.trim_end_matches("...").eq_ignore_ascii_case(text.trim_end_matches("...")) || run.command.as_str().eq_ignore_ascii_case(text),
        _ => false,
    });
    (!text.is_empty() && !lines.is_empty()).then(|| typed_out().unwrap_or(0))
}

fn run(session: Session, chrome: Chrome, line: &Line) {
    chrome.search.set(false);
    let to_cells = || if let Some(stage) = session.local::<sheet_tabs::StageNode>().0.get_untracked() {
        let _ = stage.focus();
    };
    match &line.what {
        Do::Run(run) => { let _ = session.run(run); }
        Do::Go(place) => {
            to_cells();
            session.go_to(place.clone());
        }
        Do::Sheet(sheet) => {
            to_cells();
            select_sheet_start(session, *sheet);
        }
        Do::Web(page) => dna_kit::dialog::open_page(page),
    }
}

pub(super) fn view(session: Session, chrome: Chrome, found: impl Fn(&str) -> Vec<Found> + Copy + Send + Sync + 'static) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let form = NodeRef::<leptos::html::Form>::new();
    let text = RwSignal::new(String::new());
    // The line the arrow keys went to.
    let moved = RwSignal::new(None::<usize>);
    let names = session.local::<bridge::KnownNames>().0;
    let lines = move || {
        if !chrome.search.get() {
            return Vec::new();
        }
        let sheets: Vec<_> = session.summary().map(|book| book.sheets).unwrap_or_default().into_iter().filter(|sheet| visible_tab(session, sheet)).collect();
        text.with(|text| names.with(|names| match text.trim().is_empty() {
            true => at_hand(session, &sheets, names),
            false => matching(text, found(text), &sheets, names),
        }))
    };
    let mark = move |lines: &[Line]| match moved.get() {
        Some(at) => lines.len().checked_sub(1).map(|last| at.min(last)),
        None => text.with(|text| first_mark(lines, text)),
    };
    Effect::new(move |_| {
        if chrome.search.get() {
            text.set(String::new());
            moved.set(None);
            // At once, and not with the next picture: on a slow computer the first letters went to the sheet.
            if let (Some(form), Some(field)) = (form.get_untracked(), field.get_untracked()) {
                form.set_hidden(false);
                field.set_value("");
                let _ = field.focus();
            }
        }
    });
    // It lies over the sheet: a press beside it closes it. Its button opens and closes it by itself.
    let beside = window_event_listener(leptos::ev::pointerdown, move |event| {
        if !chrome.search.get_untracked() {
            return;
        }
        let at = event.target().and_then(|at| at.dyn_into::<leptos::web_sys::Element>().ok());
        let own = at.is_some_and(|at| form.get_untracked().is_some_and(|form| form.contains(Some(&at))) || at.closest("[data-command='shell.search']").ok().flatten().is_some());
        if !own {
            chrome.search.set(false);
        }
    });
    on_cleanup(move || beside.remove());
    view! {
        <form class="dna-book-search" node_ref=form hidden=move || !chrome.search.get() on:submit=move |event| {
            event.prevent_default();
            let line = untrack(|| {
                let lines = lines();
                mark(&lines).and_then(|at| lines.get(at).cloned())
            });
            match line {
                Some(line) => run(session, chrome, &line),
                None => {
                    chrome.search.set(false);
                    let wanted = text.get_untracked();
                    if !wanted.trim().is_empty() {
                        session.go_to(wanted.trim().to_owned());
                    }
                }
            }
        }>
            <input node_ref=field aria-label="Find a command or cell" placeholder="Type a cell, a command or a question" type="search" autocomplete="off"
                role="combobox" aria-expanded="true" aria-controls="dna-book-found"
                aria-activedescendant=move || mark(&lines()).map(|at| format!("dna-book-found-{at}"))
                on:keydown=move |event| {
                    let forward = match event.key().as_str() {
                        "ArrowDown" => true,
                        "ArrowUp" => false,
                        // The browser's own Escape only empties the field.
                        "Escape" => {
                            event.prevent_default();
                            event.stop_propagation();
                            chrome.search.set(false);
                            if let Some(stage) = session.local::<sheet_tabs::StageNode>().0.get_untracked() {
                                let _ = stage.focus();
                            }
                            return;
                        }
                        _ => return,
                    };
                    event.prevent_default();
                    event.stop_propagation();
                    untrack(|| {
                        let lines = lines();
                        let Some(last) = lines.len().checked_sub(1) else { return };
                        let at = match (mark(&lines), forward) {
                            (None, true) => 0,
                            (None, false) => last,
                            (Some(at), true) => if at == last { 0 } else { at + 1 },
                            (Some(at), false) => at.checked_sub(1).unwrap_or(last),
                        };
                        moved.set(Some(at));
                        request_animation_frame(move || {
                            if let Some(line) = document().get_element_by_id(&format!("dna-book-found-{at}")) {
                                line.scroll_into_view_with_bool(false);
                            }
                        });
                    });
                }
                on:input=move |event| {
                    moved.set(None);
                    text.set(event_target_value(&event));
                }/>
            <ul class="dna-book-found" id="dna-book-found" role="listbox" aria-label="Commands, places and help">
                {move || {
                    let lines = lines();
                    let mark = mark(&lines);
                    if lines.is_empty() && chrome.search.get() {
                        return view! { <li class="dna-book-found-none" role="presentation">"Nothing has this name. Enter goes to a cell or a name."</li> }.into_any();
                    }
                    let mut part = String::new();
                    lines.into_iter().enumerate().map(|(at, line)| {
                        let heading = (line.part != part).then(|| line.part.clone());
                        part.clone_from(&line.part);
                        let data = match &line.what { Do::Run(run) => Some(run.command.to_string()), _ => None };
                        let (label, hint, keys) = (line.label.clone(), line.hint.clone(), line.keys.clone());
                        view! {
                            {heading.map(|heading| view! { <li class="dna-book-found-part" role="presentation">{heading}</li> })}
                            <li role="option" id=format!("dna-book-found-{at}") aria-selected=(mark == Some(at)).to_string()>
                                <button type="button" tabindex="-1" data-command=data on:click=move |_| run(session, chrome, &line)>
                                    <span>{label}</span>
                                    {hint.map(|hint| view! { <small>{hint}</small> })}
                                    {(!keys.is_empty()).then(|| view! { <kbd>{keys}</kbd> })}
                                </button>
                            </li>
                        }
                    }).collect_view().into_any()
                }}
            </ul>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(label: &str, command: &'static str) -> Found {
        Found { label: label.into(), location: None, keys: String::new(), run: Invocation::of(CommandId::new(command)) }
    }

    #[test]
    fn the_first_function_of_a_formula() {
        for (formula, function) in [
            ("=SUM(A1:A3)", Some("SUM")), ("=1+ROUND(SUM(A1),2)", Some("ROUND")), ("=A1*NORM.S.INV(0.5)", Some("NORM.S.INV")),
            ("=\"SUM(\"&LEN(A1)", Some("LEN")), ("='My (sheet)'!A1+ABS(B1)", Some("ABS")), ("=(A1+B1)*2", None), ("SUM(1)", None), ("=A1", None),
            // A heading of a table is no call.
            ("=Birds[Max(cm)]+AVERAGE(23,35)", Some("AVERAGE")), ("=Birds[Height(cm)]+29", None),
        ] {
            assert_eq!(functions(formula).first().map(String::as_str), function, "{formula}");
        }
    }

    #[test]
    fn commands_come_before_places_and_help_and_a_typed_place_before_all() {
        let names = ["Total_sum".to_owned()];
        let lines = matching("sum", vec![found("AutoSum", "formulas.sum")], &[], &names);
        let kinds: Vec<_> = lines.iter().map(|line| line.part.as_str()).collect();
        assert_eq!(kinds[..3], [COMMANDS, PLACES, HELP]);
        assert!(lines[2].label.starts_with("SUM:"), "{:?}", lines[2]);
        assert_eq!(first_mark(&lines, "sum"), Some(0));
        let place = matching("total_sum", Vec::new(), &[], &names);
        assert_eq!(place[0].what, Do::Go("total_sum".into()));
        assert_eq!(place.iter().filter(|line| line.part == PLACES).count(), 1, "not once more");
        assert_eq!(matching("b7", vec![found("B7 tool", "x.tool")], &[], &names)[0].what, Do::Go("b7".into()));
        assert!(matching("vba", Vec::new(), &[], &[]).iter().any(|line| line.label.starts_with("Macros")));
    }

    #[test]
    fn enter_runs_what_is_typed_out() {
        let lines = matching("sort", vec![found("Sort Ascending", "data.sort-up"), found("Sort...", "data.sort")], &[], &[]);
        assert_eq!(first_mark(&lines, "sort"), Some(1));
        assert_eq!(first_mark(&lines, "data.sort-up"), Some(0));
        assert_eq!(first_mark(&lines, " "), None);
    }

    /// docs/reviews/codex, heading-help.md.
    #[test]
    fn heading_help() {
        use calc_skin::{Change, Interest, ModelChange, Provenance, WorkbookPort, grid::Area, query::{Cells, Query}};
        use dna_kit::changes::{enter, submit};

        let page = crate::page::Page::open();
        let s = page.session;
        let edit = |changes| {
            submit(s, "Bird measurements", changes, || {}).unwrap();
            page.settle();
        };
        let a = page.at(1, 1);
        let b = page.at(2, 1);
        edit(vec![enter(a, "Height"), enter(b, "11")]);
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(a, b), headers: true, style: None, name: Some("Birds".into()),
        })]);
        edit(vec![enter(page.at(1, 3), "=Birds[Height]+AVERAGE(23,35)"),
                  enter(page.at(2, 3), "=Birds[Height]+29")]);

        let mut differences = Vec::new();
        for heading in ["Height", "Max(cm)", "Height(cm)", "Max (cm)"] {
            if heading != "Height" {
                edit(vec![enter(a, heading)]);
            }
            for (row, tail, want) in [(1, "AVERAGE(23,35)", Some("AVERAGE")), (2, "29", None)] {
                let at = page.at(row, 3);
                s.select_cell(at);
                page.settle();
                assert_eq!(s.active(), Some(at));
                let entry = s.active_entry().unwrap().input;
                assert_eq!(entry, format!("=Birds[{heading}]+{tail}"));
                let q = Cells { interest: Interest::Area(Area(at, at)) };
                let cell = Cells::decode(page.port.ask(q.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells.remove(0);
                assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                assert_eq!(cell.shown.value.display(), "40");
                let lines = at_hand(s, &s.summary().unwrap().sheets, &[]);
                let got = lines.iter().find(|l| l.hint.as_deref() == Some("Handbook"));
                let expected = want.map(|name| Do::Web(handbook_page(name).unwrap().url.into()));
                if let Some(name) = want {
                    let typed = matching(name, search::found(s, &[], name), &s.summary().unwrap().sheets, &[]);
                    assert!(typed.iter().any(|l| Some(&l.what) == expected.as_ref()));
                }
                if got.map(|l| &l.what) != expected.as_ref() {
                    differences.push((entry, got.cloned(), expected));
                }
            }
        }
        assert!(differences.is_empty(), "{differences:#?}");
    }
}
