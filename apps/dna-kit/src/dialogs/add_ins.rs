//! Tools > Add-ins: the add-ins of the program that runs the workbook, loaded and unloaded with a button.

use crate::dialog::piece::{BOX, BUTTON, GAP, Piece, known, picked};
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session, Watch, refusal_text, workshop};
use calc_skin::{
    AddinCommand, AddinFeatures, AddinKind, AddinList, AddinOrigin, AddinSecurity, AddinState, AddinSummary, AddinWay, MacroSecurity, Operation,
    Refusal, query,
};
use dna_forms::{Choose, Event, Kind as Drawn, Value as Shown};
use leptos::prelude::*;

pub const OPEN: &str = "classic.add-ins";
const LIST: FieldId = "add-ins.list";
/// The most function names one line shows.
const NAMES: usize = 12;

pub(super) static FAMILY: Family = Family {
    id: "add-ins",
    command: OPEN,
    label: "Add-ins",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "add-ins",
        title: "Add-ins",
        accept: "",
        tabs: vec![Tab { id: "add-ins", label: "Add-ins", fields: vec![Field::new(LIST, "", Kind::Own(&PARTS))] }],
    },
    begin: |session, _| {
        let local = session.local::<Local>();
        local.said.set(None);
        local.sending.set(false);
        local.chosen.set(None);
        local.watch.set(Some(session.watch(query::AddinsOf {})));
    },
    poll: |session, _, _: &mut State| match read(session) {
        Live::Ready(_) => Live::Ready(()),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: |session| {
        if let Some(watch) = session.local::<Local>().watch.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |_, _| Ok(Commit::Nothing),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    watch: RwSignal<Option<Watch<query::AddinsOf>>>,
    /// Why the program refused the last thing asked here.
    said: RwSignal<Option<String>>,
    /// A file is on its way to the program.
    sending: RwSignal<bool>,
    /// The add-in that the lower part tells about.
    chosen: RwSignal<Option<String>>,
    chooser: NodeRef<leptos::html::Input>,
}

fn read(session: Session) -> Live<AddinList> {
    match session.local::<Local>().watch.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => Live::Ready(answer.body),
        Some(Live::Refused(reason)) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn answer(session: Session, done: Result<(), Refusal>) {
    session.local::<Local>().said.set(done.err().map(refusal_text));
}

pub(crate) fn ask(session: Session, command: AddinCommand) {
    session.local::<Local>().said.set(None);
    session.operate_then(Operation::Addin(command), None, move |done| answer(session, done.map(drop)));
}

/// Give the program the file a person chose.
pub(crate) fn send(session: Session, name: String, bytes: Vec<u8>) {
    let local = session.local::<Local>();
    local.said.set(None);
    local.sending.set(true);
    session.offer_addin(name, bytes, move |done| {
        local.sending.set(false);
        answer(session, done);
    });
}

fn kind(kind: AddinKind) -> &'static str {
    match kind {
        AddinKind::Xll => "XLL",
        AddinKind::Vba => "VBA add-in",
        AddinKind::Com => "COM add-in",
        AddinKind::Office => "Office Add-in",
    }
}

fn state(state: AddinState) -> &'static str {
    match state {
        AddinState::NotLoaded => "not loaded",
        AddinState::Held => "waits for your approval",
        AddinState::Loading => "loading…",
        AddinState::Loaded => "loaded",
        AddinState::Unloading => "unloading…",
        AddinState::Failed => "could not be loaded",
    }
}

/// What the list and the first choice say: the person's own level, or `Default (Off)`.
fn level(own: Option<MacroSecurity>, default: Option<MacroSecurity>) -> String {
    match (own, default) {
        (Some(own), _) => own.label().into(),
        (None, Some(default)) => format!("Default ({})", default.label()),
        (None, None) => "Default".into(),
    }
}

/// Which macro security holds for an add-in, where it comes from and what it means for this one.
fn explained(kind: AddinKind, security: &AddinSecurity) -> Option<String> {
    use MacroSecurity::{Off, Unguarded};
    let default = security.default?;
    let program = matches!(kind, AddinKind::Xll | AddinKind::Com);
    Some(match security.own {
        Some(Off) => format!("You chose Off for this add-in, so it does not load. The default ({}) does not apply to it.", default.label()),
        Some(own) => format!("You chose {} for this add-in. The default ({}) does not apply to it.", own.label(), default.label()),
        None => {
            let then = match default {
                _ if program && default != Unguarded => "An add-in of this kind is a program with all your rights, so DNA Calc asks you before it loads it.",
                _ if program => {
                    "It loads without a question, unless its file came from the internet or a network folder, and can do anything you can do \
                     on this computer."
                }
                Unguarded if kind != AddinKind::Office => "Its code can do anything you can do on this computer.",
                Off => "When you load it all the same, it runs Guarded.",
                _ => "It runs Guarded.",
            };
            format!("You chose nothing for this add-in, so it follows the default, which is {}. {then}", default.label())
        }
    })
}

/// `Functions: TWICE, QUARTER`, with the number of those it leaves out.
fn functions(features: &AddinFeatures) -> Option<String> {
    if features.function_count == 0 {
        return None;
    }
    let mut line = format!("Functions: {}", features.functions.iter().take(NAMES).cloned().collect::<Vec<_>>().join(", "));
    match features.function_count.saturating_sub(NAMES) {
        0 => {}
        more => line.push_str(&format!(" and {more} more")),
    }
    Some(line)
}

fn is_moving(state: AddinState) -> bool {
    matches!(state, AddinState::Loading | AddinState::Unloading)
}

fn removable(addin: &AddinSummary) -> bool {
    matches!(addin.origin, AddinOrigin::File | AddinOrigin::Page) && !(addin.state == AddinState::Loaded || is_moving(addin.state))
}

static PARTS: Own = Own {
    // The lower part tells about the add-in that came last, and at first about one that waits.
    start: |session| {
        let chosen = session.local::<Local>().chosen;
        Effect::new(move |before: Option<Vec<String>>| {
            let Live::Ready(list) = read(session) else { return before.unwrap_or_default() };
            let ids: Vec<_> = list.addins.iter().map(|addin| addin.id.clone()).collect();
            let new = match &before {
                Some(before) => ids.iter().find(|id| !before.contains(id)).cloned(),
                None => list.addins.iter().find(|addin| addin.approval.is_some()).map(|addin| addin.id.clone()),
            };
            let gone = chosen.with_untracked(|chosen| chosen.as_ref().is_none_or(|chosen| !ids.contains(chosen)));
            if let Some(next) = new.or_else(|| gone.then(|| ids.first().cloned()).flatten()) {
                chosen.set(Some(next));
            } else if gone {
                chosen.set(None);
            }
            ids
        });
    },
    draw,
    hear,
    enter: |_, _| false,
};

fn hear(session: Session, event: &Event) {
    let local = session.local::<Local>();
    let Live::Ready(list) = untrack(|| read(session)) else { return };
    if let Some(("security", row)) = picked(event) {
        let Some(id) = local.chosen.get_untracked() else { return };
        let security = list.addins.iter().find(|addin| addin.id == id).and_then(|addin| addin.security.as_ref());
        let level = row.checked_sub(1).and_then(|at| security?.levels.get(at).copied());
        return ask(session, AddinCommand::MacroSecurity { id, level });
    }
    if let Some((_, row)) = picked(event) {
        return local.chosen.set(list.addins.get(row).map(|addin| addin.id.clone()));
    }
    match event {
        Event::Pressed { id } if id == "default" => {
            let _ = session.command(super::macro_security::OPEN);
        }
        Event::Changed { id, value: Shown::Flag(Some(on)) } if id == "windows" => {
            if let Some(id) = local.chosen.get_untracked() {
                ask(session, AddinCommand::WindowsCompatibility { id, on: *on });
            }
        }
        Event::Pressed { id } if id == "make" => {
            let chosen = local.chosen.get_untracked();
            let kind = list.addins.iter().find(|addin| Some(&addin.id) == chosen.as_ref()).map(|addin| addin.kind);
            crate::dialog::close(session);
            workshop::open(session, match kind {
                Some(AddinKind::Vba) => workshop::Kind::Vba,
                Some(AddinKind::Office) => workshop::Kind::Javascript,
                _ => workshop::Kind::Dotnet,
            }, false);
        }
        Event::Pressed { id } if id == "browse" => {
            if list.routes.iter().any(|route| route.way == AddinWay::Browse) {
                ask(session, AddinCommand::Browse);
            } else if let Some(input) = local.chooser.get_untracked() {
                input.click();
            }
        }
        Event::Pressed { id: pressed } => {
            let Some(id) = local.chosen.get_untracked() else { return };
            let Some(addin) = list.addins.iter().find(|addin| addin.id == id) else { return };
            match pressed.as_str() {
                "load" if addin.state == AddinState::Loaded => ask(session, AddinCommand::Unload { id }),
                "load" => ask(session, AddinCommand::Load { id, approved: false }),
                "remove" => ask(session, AddinCommand::Remove { id }),
                "approve" => ask(session, AddinCommand::Load { id, approved: true }),
                pressed => {
                    let command = pressed.strip_prefix("run").and_then(|at| addin.features.commands.get(at.parse::<usize>().ok()?));
                    if let Some(command) = command {
                        ask(session, AddinCommand::Run { id, command: command.clone() });
                    }
                }
            }
        }
        _ => {}
    }
}

fn draw(session: Session) -> Piece {
    const COLUMNS: [(&str, f64); 4] = [("Name", 150.), ("Kind", 78.), ("State", 112.), ("Macro security", 100.)];
    let local = session.local::<Local>();
    let Live::Ready(list) = read(session) else { return Piece { width: 360., ..Piece::default() } };
    // A page and a run with one level for everything have no choice for one add-in.
    let secured = list.addins.iter().any(|addin| addin.security.is_some());
    let columns = &COLUMNS[..if secured { 4 } else { 3 }];
    let width = columns.iter().map(|(_, width)| *width).sum::<f64>() + dna_forms::SCROLL_BAR + 6.;
    let mut piece = Piece { width, ..Piece::default() };
    let chosen = local.chosen.get();
    let mut y;
    if list.addins.is_empty() {
        let none = "No add-ins yet. Browse for one to use its functions in your workbooks.";
        y = piece.text("none", none, 0., 0., false, width).place.h + GAP;
    } else {
        let mut x = 3.;
        for (name, width) in columns {
            piece.text(*name, name, x, 0., true, *width);
            x += width;
        }
        let drawn = Drawn::List { columns: columns.iter().map(|(_, width)| *width).collect(), choose: Choose::One, marks: false };
        let high = dna_forms::list_height(list.addins.len().clamp(5, 12));
        let rows = piece.put("list", drawn, 0., 14., width, high);
        rows.items = list.addins.iter()
            .map(|addin| {
                let mut row = vec![addin.label.clone(), kind(addin.kind).to_owned(), state(addin.state).to_owned()];
                row.extend(secured.then(|| addin.security.as_ref().map(|security| level(security.own, security.default)).unwrap_or_default()));
                row
            }).collect();
        rows.row_marks = list.addins.iter()
            .map(|addin| vec![("data-add-in".into(), addin.label.clone()), ("data-state".into(), format!("{:?}", addin.state))]).collect();
        rows.value = Shown::Rows(list.addins.iter().position(|addin| Some(&addin.id) == chosen.as_ref()).into_iter().collect());
        rows.marks = known("add-ins");
        rows.marks.push(("aria-label".into(), "Add-ins".into()));
        y = 14. + high + GAP;
    }
    if let Some(addin) = list.addins.iter().find(|addin| Some(&addin.id) == chosen.as_ref()) {
        let mut says = vec![addin.place.clone()];
        says.extend(functions(&addin.features));
        says.extend(addin.notes.iter().cloned());
        let details = piece.text("details", &says.join("\n"), 0., y, false, width);
        details.marks = vec![("data-details".into(), addin.label.clone())];
        y += details.place.h + GAP;
        if let Some(text) = &addin.approval {
            let approval = piece.text("approval", text, 0., y, false, width);
            approval.marks = known("add-in-approval");
            y += approval.place.h + 3.;
            piece.button("approve", "Load it", &mut 0., y).marks = known("add-in-approve");
            y += BUTTON + GAP;
        }
        if let Some(text) = &addin.error {
            let error = piece.text("error", text, 0., y, false, width);
            error.marks = vec![("role".into(), "alert".into()), ("data-error".into(), addin.label.clone())];
            y += error.place.h + GAP;
        }
        if let Some(security) = &addin.security {
            piece.text("security-label", "Macro security:", 0., y + 4., false, 80.);
            let choice = piece.put("security", Drawn::Drop, 84., y, 116., BOX);
            choice.items = std::iter::once(level(None, security.default)).chain(security.levels.iter().map(|level| level.label().to_owned()))
                .map(|label| vec![label]).collect();
            let own = security.own.and_then(|own| security.levels.iter().position(|level| *level == own));
            choice.value = Shown::Rows(vec![own.map_or(0, |at| at + 1)]);
            choice.enabled = addin.state != AddinState::Loaded && !is_moving(addin.state);
            choice.marks = known("add-in-security");
            choice.marks.push(("aria-label".into(), "Macro security".into()));
            piece.button("default", "Change the default…", &mut 206., y - 1.).marks = known("add-ins-default");
            y += BUTTON + 3.;
            if let Some(says) = explained(addin.kind, security) {
                let says = piece.text("security-says", &says, 0., y, false, width);
                says.marks = known("add-in-security-says");
                y += says.place.h + GAP;
            }
        }
        if let Some(on) = addin.windows_compatibility {
            let choice = piece.put("windows", Drawn::Check, 0., y, width, 15.);
            choice.caption = "Windows compatibility: try it as it was made for Windows".into();
            choice.value = Shown::Flag(Some(on));
            choice.enabled = addin.state != AddinState::Loaded && !is_moving(addin.state);
            choice.marks = known("add-in-windows-compatibility");
            y += 15. + GAP;
        }
        let mut x = 0.;
        for (at, command) in addin.features.commands.iter().enumerate() {
            // The add-in's own, for the program to run: such as what hears of events.
            if command.starts_with('_') {
                continue;
            }
            // An Office Add-in's own label says what its button does.
            let label = if addin.kind == AddinKind::Office { command.clone() } else { format!("Run {command}") };
            if x > 0. && x + dna_forms::text_size(&label, false, None).0 + 12. > width {
                (x, y) = (0., y + BUTTON + 3.);
            }
            let run = piece.button(format!("run{at}"), &label, &mut x, y);
            run.marks = known("add-in-run");
            run.marks.push(("data-command".into(), command.clone()));
        }
        if x > 0. {
            y += BUTTON + GAP;
        }
    }
    let mut x = 0.;
    let offers = list.routes.iter().any(|route| matches!(route.way, AddinWay::Browse | AddinWay::Send));
    let browse = piece.button("browse", "Browse…", &mut x, y);
    browse.enabled = offers && !local.sending.get();
    browse.marks = known("add-in-browse");
    if let Some(addin) = list.addins.iter().find(|addin| Some(&addin.id) == chosen.as_ref()) {
        let load = piece.button("load", if addin.state == AddinState::Loaded { "Unload" } else { "Load" }, &mut x, y);
        load.enabled = !is_moving(addin.state);
        load.marks = known("add-in-load");
        let remove = piece.button("remove", "Remove", &mut x, y);
        remove.enabled = removable(addin);
        remove.marks = known("add-in-remove");
    }
    let make = piece.button("make", "Make your own…", &mut x, y);
    make.tip = "Opens the Workshop, where you choose what you write add-ins in".into();
    make.marks = known("add-in-make");
    y += BUTTON + GAP;
    let notice = local.said.get().or(list.notice).unwrap_or_default();
    let notice = piece.text("notice", &notice, 0., y, false, width);
    notice.marks = known("add-ins-notice");
    notice.marks.push(("role".into(), "status".into()));
    y += notice.place.h + 3.;
    let refused: Vec<_> = list.routes.iter().filter_map(|route| match &route.way {
        AddinWay::Refused { reason } => Some(reason.as_str()),
        _ => None,
    }).collect();
    if !refused.is_empty() {
        piece.text("refused", &refused.join("\n"), 0., y, false, width);
    }
    piece
}

/// The file chooser, out of sight. A window mounts it once.
pub fn chooser(session: Session) -> impl IntoView {
    let local = session.local::<Local>();
    // XLLs are on offer too, so that choosing one says why a page cannot run it.
    view! {
        <input type="file" hidden=true accept=".xlam,.xla,.xll,.zip,.wasm" node_ref=local.chooser data-dnacalc="add-in-file"
            on:change=move |event| crate::files::read(session, &event, move |read| match read {
                Ok(files) => for (name, bytes) in files { send(session, name, bytes) },
                Err(why) => local.said.set(Some(why)),
            })/>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn an_add_in_says_whether_it_follows_the_default_and_what_that_is() {
        use MacroSecurity::{Off, Unguarded};
        let says = |kind, own, default| explained(kind, &AddinSecurity { own, levels: Vec::new(), default: Some(default) }).unwrap();
        assert_eq!((level(None, Some(Off)), level(Some(Unguarded), Some(Off))), ("Default (Off)".into(), "Unguarded".into()));
        let follows = says(AddinKind::Com, None, Off);
        assert!(follows.contains("follows the default, which is Off.") && follows.contains("asks you before"), "{follows}");
        assert!(says(AddinKind::Xll, None, Unguarded).contains("without a question"));
        assert!(says(AddinKind::Vba, None, Off).ends_with("it runs Guarded."));
        assert!(says(AddinKind::Office, None, Unguarded).ends_with("It runs Guarded."));
        assert!(says(AddinKind::Vba, Some(MacroSecurity::Guarded), Unguarded).contains("You chose Guarded for this add-in. The default (Unguarded) does not"));
        // An older program does not tell the default.
        assert_eq!(explained(AddinKind::Vba, &AddinSecurity::default()), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn a_long_function_list_is_cut_and_counted() {
        let names = |count: usize| (0..count).map(|index| format!("F{index:03}")).collect::<Vec<_>>();
        assert_eq!(functions(&AddinFeatures::of(names(0), false)), None);
        assert_eq!(functions(&AddinFeatures::of(names(2), false)).as_deref(), Some("Functions: F000, F001"));
        let long = functions(&AddinFeatures::of(names(300), false)).unwrap();
        assert!(long.starts_with("Functions: F000, ") && long.ends_with("F011 and 288 more"), "{long}");
    }
}
