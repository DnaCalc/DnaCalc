//! Customize the Ribbon: the commands to choose from beside the ribbon's tabs, the groups of the chosen tab and the
//! commands of a group the person made. OK changes the person's settings in one step.

use crate::arrange;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::dialogs::settings_file;
use crate::dialogs::customize_toolbar::{Offer, POPULAR, categories, offers};
use crate::Live;
use dna_skin_runtime::ribbon::RibbonProfile;
use dna_skin_runtime::ribbon::customize::Layer;
use dna_skin_runtime::ribbon::personal::{Item, Tree};
use serde_json::json;

pub const COMMAND: &str = "classic.customize-ribbon";
/// Keeps the person's changes of the ribbon, or puts the ribbon back with `null`.
pub const ARRANGE: &str = "ribbon.arrange";

const FROM: FieldId = "ribbon.from";
const COMMANDS: FieldId = "ribbon.commands";
const ADD: FieldId = "ribbon.add";
const REMOVE: FieldId = "ribbon.remove";
const ROWS: FieldId = "ribbon.rows";
const UP: FieldId = "ribbon.up";
const DOWN: FieldId = "ribbon.down";
const NEW_TAB: FieldId = "ribbon.new-tab";
const NEW_GROUP: FieldId = "ribbon.new-group";
const RESET: FieldId = "ribbon.reset";
const NAME: FieldId = "ribbon.name";
const SHOWN: FieldId = "ribbon.shown";
const IMPORT_FILE: FieldId = "ribbon.import";
const EXPORT_FILE: FieldId = "ribbon.export";
/// Never shown: the changes so far.
const DRAFT: FieldId = "ribbon.draft";

/// A row by the places of its tab, group and command.
type Row = (usize, Option<usize>, Option<usize>);

fn text((tab, group, item): Row) -> String {
    let part = |at: Option<usize>| at.map(|at| format!(".{at}")).unwrap_or_default();
    format!("{tab}{}{}", part(group), part(item))
}

fn row(text: &str) -> Option<Row> {
    let mut parts = text.split('.').map(|part| part.parse().ok());
    Some((parts.next()??, parts.next().flatten(), parts.next().flatten()))
}

fn chosen(state: &State) -> Option<Row> {
    row(state.choice(ROWS)?)
}

fn draft(state: &State) -> Tree {
    let layer: Option<Layer> = serde_json::from_str(state.text(DRAFT)).ok();
    Tree::of(RibbonProfile::excel(), layer.as_ref())
}

/// The name of what a row stands for.
fn name(tree: &Tree, (tab, group, item): Row) -> Option<&str> {
    let tab = tree.tabs.get(tab)?;
    let Some(group) = group else { return Some(&tab.label) };
    let group = tab.groups.get(group)?;
    let Some(item) = item else { return Some(&group.label) };
    group.items.get(item).map(|item| item.label.as_str())
}

/// Shows the draft with a row chosen. The groups of the chosen tab stand open under it.
fn show(state: &mut State, tree: &Tree, at: Row) {
    let mut rows = Vec::new();
    let mut add = |row: Row, label: String| rows.push(Choice::new(text(row), label.replace('&', "&&")));
    for (index, tab) in tree.tabs.iter().enumerate() {
        let custom = if tab.own { " (Custom)" } else { "" };
        add((index, None, None), format!("{} {}{custom}", if tab.visible { '☑' } else { '☐' }, tab.label));
        if index != at.0 {
            continue;
        }
        for (place, group) in tab.groups.iter().enumerate() {
            let custom = if group.own { " (Custom)" } else { "" };
            add((index, Some(place), None), format!("\u{2003}\u{2003}{}{custom}", group.label));
            for (held, item) in group.items.iter().enumerate() {
                add((index, Some(place), Some(held)), format!("\u{2003}\u{2003}\u{2003}\u{2003}{}", item.label));
            }
        }
    }
    state.set_choices(ROWS, rows);
    state.set_choice(ROWS, text(at));
    state.set_text(NAME, name(tree, at).unwrap_or_default().to_owned());
    state.set_flag(SHOWN, tree.tabs.get(at.0).is_some_and(|tab| tab.visible));
}

fn keep(state: &mut State, tree: &Tree) {
    let layer = tree.layer(RibbonProfile::excel());
    state.set_text(DRAFT, layer.map(|layer| serde_json::to_string(&layer).unwrap_or_default()).unwrap_or_default());
}

fn list(category: &str) -> Vec<Choice> {
    offers(category).into_iter()
        .map(|offer| Choice::new(json!([offer.command, offer.args, offer.def]).to_string(), offer.label.replace('&', "&&"))).collect()
}

fn offered(state: &State) -> Option<Offer> {
    let value = state.choice(COMMANDS)?;
    let label = state.list_choices(COMMANDS).iter().find(|choice| choice.value == value)?.label.replace("&&", "&");
    let (command, args, def) = serde_json::from_str(value).ok()?;
    Some(Offer { command, args, def, label })
}

/// Whether the row can go up or down among its own kind.
fn moves(tree: &Tree, (tab, group, item): Row, down: bool) -> bool {
    let of = |at: usize, count: usize| if down { at + 1 < count } else { at > 0 };
    match (group, item) {
        (None, _) => of(tab, tree.tabs.len()),
        (Some(group), None) => of(group, tree.tabs[tab].groups.len()),
        (Some(group), Some(item)) => of(item, tree.tabs[tab].groups[group].items.len()),
    }
}

/// What Remove may take: a built-in tab is only hidden.
fn removable(tree: &Tree, (tab, group, _): Row) -> bool {
    group.is_some() || tree.tabs.get(tab).is_some_and(|tab| tab.own)
}

fn press(state: &mut State, field: FieldId) {
    let mut tree = draft(state);
    let at @ (tab, group, item) = chosen(state).unwrap_or((0, None, None));
    if name(&tree, at).is_none() {
        return;
    }
    let to = match field {
        ADD => {
            let (Some(offer), Some(group)) = (offered(state), group) else { return };
            let command = offer.def.is_none().then_some((offer.command.as_str(), offer.args));
            let added = tree.add(tab, group, item, Item { id: offer.def.unwrap_or_default(), label: offer.label }, command);
            let Ok(item) = added else { return };
            (tab, Some(group), Some(item))
        }
        REMOVE if removable(&tree, at) => match (group, item) {
            (Some(group), Some(item)) => {
                tree.tabs[tab].groups[group].items.remove(item);
                (tab, Some(group), None)
            }
            (Some(group), None) => {
                tree.tabs[tab].groups.remove(group);
                (tab, None, None)
            }
            _ => {
                tree.tabs.remove(tab);
                (tab.saturating_sub(1), None, None)
            }
        },
        UP | DOWN if moves(&tree, at, field == DOWN) => {
            let next = |at: usize| if field == DOWN { at + 1 } else { at - 1 };
            match (group, item) {
                (Some(group), Some(item)) => {
                    tree.tabs[tab].groups[group].items.swap(item, next(item));
                    (tab, Some(group), Some(next(item)))
                }
                (Some(group), None) => {
                    tree.tabs[tab].groups.swap(group, next(group));
                    (tab, Some(next(group)), None)
                }
                _ => {
                    tree.tabs.swap(tab, next(tab));
                    (next(tab), None, None)
                }
            }
        }
        NEW_TAB => (tree.new_tab(tab), None, None),
        NEW_GROUP => (tab, tree.new_group(tab, group), None),
        RESET => {
            tree = Tree::of(RibbonProfile::excel(), None);
            (0, None, None)
        }
        _ => return,
    };
    keep(state, &tree);
    show(state, &tree, to);
}

fn changed(state: &mut State, field: FieldId) {
    match field {
        FROM => {
            let category = state.choice(FROM).unwrap_or(POPULAR).to_owned();
            state.set_choices(COMMANDS, list(&category));
            state.set(COMMANDS, Value::Choice(None));
        }
        ROWS => if let Some(at) = chosen(state) {
            show(state, &draft(state), at);
        },
        SHOWN => if let Some((tab, ..)) = chosen(state) {
            let mut tree = draft(state);
            tree.tabs[tab].visible = state.flag(SHOWN) == Some(true);
            keep(state, &tree);
            show(state, &tree, chosen(state).unwrap_or((tab, None, None)));
        },
        NAME => if let Some(at @ (tab, group, None)) = chosen(state) {
            let typed = state.text(NAME).to_owned();
            // The old name stays until there is another one.
            if typed.trim().is_empty() {
                return;
            }
            let mut tree = draft(state);
            match group {
                Some(group) => tree.tabs[tab].groups[group].label = typed.trim().to_owned(),
                None => tree.tabs[tab].label = typed.trim().to_owned(),
            }
            keep(state, &tree);
            show(state, &tree, at);
            state.set_text(NAME, typed);
        },
        _ => {}
    }
}

pub(super) static FAMILY: Family = Family {
    id: "customize-ribbon",
    command: COMMAND,
    label: "Customize Ribbon",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "customize-ribbon",
        title: "Customize the Ribbon",
        accept: "OK",
        tabs: vec![Tab {
            id: "customize-ribbon",
            label: "Ribbon",
            fields: vec![
                Field::new(FROM, "&Choose commands from:", Kind::DropDown(categories())),
                Field::new(COMMANDS, "C&ommands:", Kind::List(list(POPULAR), 14)),
                Field::new(ADD, "&Add >>", Kind::Button).beside(),
                Field::new(REMOVE, "<< &Remove", Kind::Button),
                Field::new(ROWS, "&Main tabs:", Kind::List(Vec::new(), 14)).beside(),
                Field::new(UP, "Move &Up", Kind::Button).beside(),
                Field::new(DOWN, "Move &Down", Kind::Button),
                Field::new(NEW_TAB, "New &Tab", Kind::Button),
                Field::new(NEW_GROUP, "New &Group", Kind::Button),
                Field::new(RESET, "R&eset", Kind::Button),
                Field::new(NAME, "&Name:", Kind::Edit { max_length: 100 }).below(),
                Field::new(SHOWN, "&Show this tab", Kind::Check),
                Field::new(IMPORT_FILE, "&Import customization file…", Kind::Button),
                Field::new(EXPORT_FILE, "E&xport all customizations", Kind::Button),
                Field::new(DRAFT, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        state.set_choice(FROM, POPULAR);
        let layer = arrange::ribbon::layer(session);
        let tree = Tree::of(RibbonProfile::excel(), layer.as_ref());
        keep(state, &tree);
        show(state, &tree, (0, None, None));
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, field| {
        let tree = matches!(field, ADD | REMOVE | UP | DOWN).then(|| draft(state));
        let at = chosen(state).filter(|at| tree.as_ref().is_none_or(|tree| name(tree, *at).is_some()));
        match (field, tree, at) {
            // Commands go only into a group the person made.
            (ADD, Some(tree), Some((tab, Some(group), _))) => tree.tabs[tab].groups[group].own && state.choice(COMMANDS).is_some(),
            (ADD, ..) => false,
            (REMOVE, Some(tree), Some(at)) => removable(&tree, at),
            (UP | DOWN, Some(tree), Some(at)) => moves(&tree, at, field == DOWN),
            (REMOVE | UP | DOWN | NEW_GROUP | SHOWN, _, None) => false,
            (NAME, _, at) => at.is_some_and(|(_, _, item)| item.is_none()),
            (RESET, ..) => !state.text(DRAFT).is_empty(),
            // The file has what is kept, not what is still to be confirmed.
            (EXPORT_FILE, ..) => !state.changed(DRAFT),
            _ => true,
        }
    },
    shown: |_, field| field != DRAFT,
    changed,
    press,
    act: |session, _, field| match field {
        IMPORT_FILE => settings_file::run(session, settings_file::IMPORT),
        EXPORT_FILE => settings_file::run(session, settings_file::EXPORT),
        _ => {}
    },
    custom: Family::no_custom,
    commit: |state, _| {
        if !state.changed(DRAFT) {
            return Ok(Commit::Nothing);
        }
        let layer = match state.text(DRAFT) {
            "" => serde_json::Value::Null,
            text => serde_json::from_str(text).map_err(|error| error.to_string())?,
        };
        Ok(Commit::Command(ARRANGE, layer))
    },
    done: Family::no_done,
    modal: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_gfmgq__a_tab_of_ones_own_takes_commands_and_a_built_in_group_takes_none() {
        let target = Target {
            workbook: calc_skin::WorkbookId(1),
            revision: calc_skin::Revision(1),
            sheet: calc_skin::grid::Sheet(0, 1),
            areas: Vec::new(),
            active: calc_skin::grid::Key(0, 1, 1, 1),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        let tree = Tree::of(RibbonProfile::excel(), None);
        keep(&mut state, &tree);
        show(&mut state, &tree, (0, None, None));
        state.settle();
        let enabled = |state: &State, field| (FAMILY.enabled)(state, field);
        let undo = state.list_choices(COMMANDS).iter().find(|choice| choice.label == "Undo").unwrap().value.clone();
        state.set_choice(COMMANDS, undo);
        assert!(!enabled(&state, ADD) && !enabled(&state, REMOVE) && !enabled(&state, UP) && enabled(&state, DOWN));
        state.set_choice(ROWS, "0.0");
        changed(&mut state, ROWS);
        assert!(!enabled(&state, ADD) && enabled(&state, REMOVE), "Home's first group can only go");

        state.set_choice(ROWS, "0");
        press(&mut state, NEW_TAB);
        state.set_text(NAME, "Mine");
        changed(&mut state, NAME);
        assert_eq!((state.choice(ROWS), draft(&state).tabs[1].label.as_str()), (Some("1"), "Mine"));
        state.set_choice(ROWS, "1.0");
        changed(&mut state, ROWS);
        assert!(enabled(&state, ADD));
        press(&mut state, ADD);
        assert_eq!(state.choice(ROWS), Some("1.0.0"));
        let layer: Layer = serde_json::from_str(state.text(DRAFT)).unwrap();
        let (profile, notes) = Tree::applied(RibbonProfile::excel(), &layer);
        assert!(notes.is_empty() && profile.check(None).is_empty());

        press(&mut state, RESET);
        assert!(!state.changed(DRAFT) && !enabled(&state, RESET));
        assert!(matches!((FAMILY.commit)(&state, &target), Ok(Commit::Nothing)));
    }
}
