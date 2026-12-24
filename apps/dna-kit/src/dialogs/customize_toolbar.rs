//! Customize the Quick Access Toolbar: the commands to choose from, by category, beside the toolbar's own places in
//! order. OK changes the person's settings in one step, and Cancel leaves them as they were.

use crate::arrange::qat;
use crate::commands::CommandId;
use crate::dialogs::settings_file;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use dna_skin_runtime::qat::{LISTED, Qat, QatPlacement, QatPosition};
use dna_skin_runtime::ribbon::{Control, ControlKind, Resolved, RibbonProfile, Section};
use serde_json::{Value, json};

pub const COMMAND: &str = "classic.customize-toolbar";
/// Puts a whole toolbar, `{ position, placements }`, in the place of the person's.
pub const ARRANGE: &str = "qat.arrange";

const FROM: FieldId = "toolbar.from";
const COMMANDS: FieldId = "toolbar.commands";
const ADD: FieldId = "toolbar.add";
const PLACES: FieldId = "toolbar.places";
const REMOVE: FieldId = "toolbar.remove";
const UP: FieldId = "toolbar.up";
const DOWN: FieldId = "toolbar.down";
const RESET: FieldId = "toolbar.reset";
const BELOW: FieldId = "toolbar.below";
const IMPORT_FILE: FieldId = "toolbar.import";
const EXPORT_FILE: FieldId = "toolbar.export";

pub(super) const POPULAR: &str = "popular";
const ALL: &str = "all";
const SEPARATOR: &str = "<Separator>";

fn profile() -> Option<&'static Resolved> {
    RibbonProfile::resolved(&RibbonProfile::excel().id)
}

/// A control the toolbar can hold: a button that runs one command.
fn fits(control: &Control) -> bool {
    matches!(control.kind, ControlKind::Button | ControlKind::Toggle | ControlKind::Split | ControlKind::CheckBox)
        && control.command.is_some() && control.missing.is_none() && !control.hidden && !control.label.is_empty()
}

/// Its caption, and the menu it is in where there is one: `Red (Font Color)`.
fn caption(ribbon: &Resolved, control: &Control) -> String {
    let menu = control.parent.as_deref().and_then(|parent| ribbon.control(parent))
        .filter(|parent| matches!(parent.kind, ControlKind::Menu | ControlKind::Split | ControlKind::Gallery) && parent.label != control.label);
    menu.map_or_else(|| control.label.clone(), |menu| format!("{} ({})", control.label, menu.label))
}

fn choice(command: &str, args: &Value, label: String) -> Choice {
    Choice::new(json!([command, args]).to_string(), label)
}

/// The tabs that have commands, as categories.
fn tabs() -> Vec<(String, String)> {
    let Some(ribbon) = profile() else { return Vec::new() };
    ribbon.controls.iter().filter(|control| control.kind == ControlKind::Tab && control.section == Section::Tabs && !control.hidden)
        .map(|tab| (tab.key.clone(), format!("{} Tab", tab.label))).collect()
}

/// The tab that holds a control.
fn tab_of<'a>(ribbon: &'a Resolved, mut control: &'a Control) -> Option<&'a Control> {
    while let Some(parent) = control.parent.as_deref() {
        control = ribbon.control(parent)?;
    }
    (control.kind == ControlKind::Tab).then_some(control)
}

/// The categories to choose commands from.
pub(super) fn categories() -> Vec<Choice> {
    [(POPULAR.to_owned(), "Popular Commands".to_owned()), (ALL.to_owned(), "All Commands".to_owned())]
        .into_iter().chain(tabs()).map(|(value, label)| Choice::new(value, label)).collect()
}

/// A command that can be put on the toolbar or into a group.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    pub command: String,
    pub args: Value,
    /// The ribbon control that runs it, where one does.
    pub def: Option<String>,
    pub label: String,
}

/// The commands of a category by their captions.
pub(super) fn offers(category: &str) -> Vec<Offer> {
    let popular = || LISTED.iter()
        .map(|(command, label)| Offer { command: (*command).into(), args: Value::Null, def: None, label: (*label).into() });
    if category == POPULAR {
        return popular().collect();
    }
    let Some(ribbon) = profile() else { return Vec::new() };
    let on_ribbon = ribbon.controls.iter().filter(|control| control.section == Section::Tabs && fits(control))
        .filter(|control| category == ALL || tab_of(ribbon, control).is_some_and(|tab| tab.key == category))
        .map(|control| Offer {
            command: control.command.clone().unwrap_or_default(),
            args: control.args.clone(),
            def: Some(control.def.clone()),
            label: caption(ribbon, control),
        });
    let mut own: Vec<Offer> = Vec::new();
    for offer in on_ribbon.chain(popular().filter(|_| category == ALL)) {
        if !own.iter().any(|other| other.command == offer.command && other.args == offer.args) {
            own.push(offer);
        }
    }
    own.sort_by_key(|offer| offer.label.to_lowercase());
    own
}

fn commands(category: &str) -> Vec<Choice> {
    std::iter::once(Choice::new(SEPARATOR, SEPARATOR))
        .chain(offers(category).into_iter().map(|offer| choice(&offer.command, &offer.args, offer.label.replace('&', "&&")))).collect()
}

/// What a place is called: its name in the toolbar's own menu, on the ribbon, or in the list of commands.
fn name(session: Session, place: &QatPlacement) -> String {
    if place.separator {
        return SEPARATOR.into();
    }
    if let Some((_, label)) = LISTED.iter().find(|(command, _)| *command == place.command && place.args.is_null()) {
        return (*label).into();
    }
    profile()
        .and_then(|ribbon| ribbon.controls.iter()
            .find(|control| fits(control) && control.command.as_deref() == Some(place.command.as_str()) && control.args == place.args)
            .map(|control| caption(ribbon, control)))
        .or_else(|| session.command_label(&CommandId::from(place.command.as_str())))
        .unwrap_or_else(|| place.command.clone())
        // A list reads `&` as the mark of a key.
        .replace('&', "&&")
}

fn held(choice: &Choice) -> Option<QatPlacement> {
    serde_json::from_str(&choice.value).ok()
}

fn listed(place: &QatPlacement, label: String) -> Choice {
    Choice::new(serde_json::to_string(place).unwrap_or_default(), label)
}

fn show(state: &mut State, toolbar: &Qat, name: impl Fn(&QatPlacement) -> String) {
    let places = toolbar.placements.iter().filter(|place| !place.hidden).map(|place| listed(place, name(place))).collect();
    state.set_choices(PLACES, places);
    state.set_flag(BELOW, toolbar.position == QatPosition::Below);
}

/// The place that is chosen, by its number.
fn chosen(state: &State) -> Option<usize> {
    let chosen = state.choice(PLACES)?;
    state.list_choices(PLACES).iter().position(|choice| choice.value == chosen)
}

fn toolbar(state: &State) -> Qat {
    Qat {
        position: if state.flag(BELOW) == Some(true) { QatPosition::Below } else { QatPosition::Above },
        placements: state.list_choices(PLACES).iter().filter_map(held).collect(),
    }
}

fn add(state: &mut State) {
    let Some(taken) = state.choice(COMMANDS).map(str::to_owned) else { return };
    let label = state.list_choices(COMMANDS).iter().find(|choice| choice.value == taken).map(|choice| choice.label.clone());
    let mut now = toolbar(state);
    let mut labels: Vec<_> = state.list_choices(PLACES).iter().map(|choice| choice.label.clone()).collect();
    let at = chosen(state).map_or(now.placements.len(), |at| at + 1);
    if taken == SEPARATOR {
        now.insert_separator(at);
        labels.insert(at, SEPARATOR.into());
    } else {
        let Ok((command, args)) = serde_json::from_str::<(String, Value)>(&taken) else { return };
        if let Some(there) = now.placements.iter().position(|place| place.command == command && place.args == args) {
            // Only a separator stands on the toolbar more than once.
            let value = state.list_choices(PLACES)[there].value.clone();
            state.set_choice(PLACES, value);
            return;
        }
        let key = now.add(&command, args);
        let _ = now.move_to(&key, at);
        labels.insert(at, label.unwrap_or(command));
    }
    put(state, &now, labels, Some(at));
}

/// Shows the toolbar as it is now with the place at `at` chosen.
fn put(state: &mut State, now: &Qat, labels: Vec<String>, at: Option<usize>) {
    let choices: Vec<_> = now.placements.iter().zip(labels).map(|(place, label)| listed(place, label)).collect();
    let value = at.and_then(|at| choices.get(at.min(choices.len().saturating_sub(1)))).map(|choice| choice.value.clone());
    state.set_choices(PLACES, choices);
    state.set(PLACES, crate::dialog::Value::Choice(value));
}

fn press(state: &mut State, field: FieldId) {
    let mut now = toolbar(state);
    let mut labels: Vec<_> = state.list_choices(PLACES).iter().map(|choice| choice.label.clone()).collect();
    match (field, chosen(state)) {
        (ADD, _) => add(state),
        (REMOVE, Some(at)) => {
            now.placements.remove(at);
            labels.remove(at);
            put(state, &now, labels, Some(at));
        }
        (UP, Some(at)) if at > 0 => {
            now.placements.swap(at, at - 1);
            labels.swap(at, at - 1);
            put(state, &now, labels, Some(at - 1));
        }
        (DOWN, Some(at)) if at + 1 < labels.len() => {
            now.placements.swap(at, at + 1);
            labels.swap(at, at + 1);
            put(state, &now, labels, Some(at + 1));
        }
        (RESET, _) => show(state, &Qat::default(), |place| {
            LISTED.iter().find(|(command, _)| *command == place.command).map_or_else(|| place.command.clone(), |(_, label)| (*label).into())
        }),
        _ => {}
    }
}

pub(super) static FAMILY: Family = Family {
    id: "customize-toolbar",
    command: COMMAND,
    label: "Customize Quick Access Toolbar",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "customize-toolbar",
        title: "Customize the Quick Access Toolbar",
        accept: "OK",
        tabs: vec![Tab {
            id: "customize-toolbar",
            label: "Quick Access Toolbar",
            fields: vec![
                Field::new(FROM, "&Choose commands from:", Kind::DropDown(categories())),
                Field::new(COMMANDS, "C&ommands:", Kind::List(commands(POPULAR), 12)),
                Field::new(ADD, "&Add >>", Kind::Button).beside(),
                Field::new(REMOVE, "<< &Remove", Kind::Button),
                Field::new(PLACES, "&Quick Access Toolbar:", Kind::List(Vec::new(), 12)).beside(),
                Field::new(UP, "Move &Up", Kind::Button).beside(),
                Field::new(DOWN, "Move &Down", Kind::Button),
                Field::new(RESET, "R&eset", Kind::Button),
                Field::new(BELOW, "&Show Quick Access Toolbar below the Ribbon", Kind::Check).below(),
                Field::new(IMPORT_FILE, "&Import customization file…", Kind::Button),
                Field::new(EXPORT_FILE, "E&xport all customizations", Kind::Button),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        state.set_choice(FROM, POPULAR);
        show(state, &qat::toolbar(session), |place| name(session, place));
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, field| match field {
        ADD => state.choice(COMMANDS).is_some(),
        REMOVE => chosen(state).is_some(),
        UP => chosen(state).is_some_and(|at| at > 0),
        DOWN => chosen(state).is_some_and(|at| at + 1 < state.list_choices(PLACES).len()),
        RESET => toolbar(state) != Qat::default(),
        // The file has what is kept, not what is still to be confirmed.
        EXPORT_FILE => !state.list_changed(PLACES) && !state.changed(BELOW),
        _ => true,
    },
    shown: Family::always,
    changed: |state, field| if field == FROM {
        let category = state.choice(FROM).unwrap_or(POPULAR).to_owned();
        state.set_choices(COMMANDS, commands(&category));
        state.set(COMMANDS, crate::dialog::Value::Choice(None));
    },
    press,
    act: |session, _, field| match field {
        IMPORT_FILE => settings_file::run(session, settings_file::IMPORT),
        EXPORT_FILE => settings_file::run(session, settings_file::EXPORT),
        _ => {}
    },
    custom: Family::no_custom,
    commit: |state, _| {
        if !state.list_changed(PLACES) && !state.changed(BELOW) {
            return Ok(Commit::Nothing);
        }
        serde_json::to_value(toolbar(state)).map(|toolbar| Commit::Command(ARRANGE, toolbar)).map_err(|error| error.to_string())
    },
    done: Family::no_done,
    modal: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(toolbar: &Qat) -> State {
        let target = Target {
            workbook: calc_skin::WorkbookId(1),
            revision: calc_skin::Revision(1),
            sheet: calc_skin::grid::Sheet(0, 1),
            areas: Vec::new(),
            active: calc_skin::grid::Key(0, 1, 1, 1),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        show(&mut state, toolbar, |place| place.command.clone());
        state.settle();
        state
    }

    fn shown(state: &State) -> Vec<String> {
        toolbar(state).placements.iter().map(|place| place.command.clone()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_gfmgq__commands_are_added_moved_and_removed_in_the_draft() {
        let mut state = opened(&Qat::default());
        assert!(!state.list_changed(PLACES));
        let bold = commands("h").into_iter().find(|choice| choice.label == "Bold").expect("Home has Bold").value;
        state.set_choices(COMMANDS, commands("h"));
        state.set_choice(COMMANDS, bold);
        press(&mut state, ADD);
        assert_eq!(shown(&state), ["file.save", "edit.undo", "edit.redo", "grid.bold"]);
        press(&mut state, ADD);
        assert_eq!(shown(&state).len(), 4, "a command stands there once");
        press(&mut state, UP);
        press(&mut state, UP);
        assert_eq!(shown(&state), ["file.save", "grid.bold", "edit.undo", "edit.redo"]);
        state.set_choice(COMMANDS, SEPARATOR);
        press(&mut state, ADD);
        press(&mut state, ADD);
        assert_eq!(shown(&state), ["file.save", "grid.bold", "", "", "edit.undo", "edit.redo"]);
        assert!(toolbar(&state).faults().is_empty());
        press(&mut state, REMOVE);
        press(&mut state, DOWN);
        assert_eq!(shown(&state).len(), 5);
        press(&mut state, RESET);
        assert_eq!(toolbar(&state), Qat::default());
        assert!(!(FAMILY.enabled)(&state, RESET));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_gfmgq__every_tab_is_a_category_and_no_command_is_listed_twice() {
        let all = commands(ALL);
        let values: std::collections::BTreeSet<_> = all.iter().map(|choice| &choice.value).collect();
        assert_eq!(values.len(), all.len());
        assert!(all.len() > 200, "{}", all.len());
        for (tab, label) in tabs() {
            assert!(label.ends_with(" Tab"));
            assert!(commands(&tab).iter().all(|choice| values.contains(&choice.value)), "{tab}");
        }
    }
}
