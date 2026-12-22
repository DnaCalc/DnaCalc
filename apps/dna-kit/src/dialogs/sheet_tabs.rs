//! The worksheet tab menu's dialogs and commands (dc-e0v7r): Delete, Move or Copy, Tab Color,
//! Hide, Unhide and Select All Sheets, as Excel's tab menu has them. Each targets the active
//! sheet: the tab menu selects its tab first.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::Sheet;
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;
use calc_skin::{ModelChange, PaletteColor, Refusal, query};

pub const DELETE: &str = "classic.delete-sheet";
pub const MOVE_COPY: &str = "classic.move-copy-sheet";
pub const TAB_COLOR: &str = "classic.tab-color";
pub const HIDE: &str = "classic.hide-sheet";
pub const UNHIDE: &str = "classic.unhide-sheet";
pub const SELECT_ALL: &str = "classic.select-all-sheets";

const BOOK: FieldId = "move-copy.book";
const BEFORE: FieldId = "move-copy.before";
const COPY: FieldId = "move-copy.copy";
const HIDDEN: FieldId = "unhide.sheet";
const COLOR: FieldId = "tab-color.color";

fn sheet_value(sheet: Sheet) -> String {
    format!("{}:{}", sheet.0, sheet.1)
}

fn parse_sheet(value: &str) -> Option<Sheet> {
    let (slot, generation) = value.split_once(':')?;
    Some(Sheet(slot.parse().ok()?, generation.parse().ok()?))
}

pub(super) static MOVE_COPY_FAMILY: Family = Family {
    id: "move-copy",
    command: MOVE_COPY,
    label: "Move or Copy",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::sheet,
    spec: |_| Spec {
        id: "move-copy",
        title: "Move or Copy",
        accept: "OK",
        tabs: vec![Tab {
            id: "move-copy",
            label: "Move or Copy",
            fields: vec![
                Field::new(BOOK, "&To book:", Kind::DropDown(Vec::new())).in_group("Move selected sheets"),
                Field::new(BEFORE, "&Before sheet:", Kind::List(Vec::new(), 8)).in_group("Move selected sheets"),
                Field::new(COPY, "&Create a copy", Kind::Check),
            ],
        }],
    },
    begin: Family::no_read,
    poll: move_poll,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: move_commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

fn move_poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(book) = session.summary() else { return Live::Loading };
    state.set_choices(BOOK, vec![Choice::new("this", book.name.clone())]);
    state.set_choice(BOOK, "this");
    // Each choice holds the place the sheet takes in the whole sheet order, hidden sheets
    // included, the place it has now, and the sheet it goes before, for a copy: "to/from/sheet".
    let order: Vec<_> = book.sheets.iter().map(|entry| entry.sheet).collect();
    let Some(from) = order.iter().position(|sheet| *sheet == target.sheet) else {
        return Live::Refused(Refusal::Invalid { reason: "The worksheet is unavailable.".into() });
    };
    let value = |before: Option<Sheet>| destination(&order, target.sheet, before)
        .map(|to| format!("{to}/{}/{}", from + 1, before.map_or_else(String::new, sheet_value)));
    let mut choices: Vec<_> = book.sheets.iter()
        .filter(|entry| entry.visible)
        .filter_map(|entry| Some(Choice::new(value(Some(entry.sheet))?, entry.name.clone())))
        .collect();
    let end = value(None).unwrap_or_default();
    choices.push(Choice::new(end.clone(), "(move to end)"));
    // Excel selects the sheet after the one being moved.
    let next = book.sheets.iter().filter(|entry| entry.visible)
        .skip_while(|entry| entry.sheet != target.sheet).nth(1)
        .and_then(|entry| value(Some(entry.sheet)))
        .unwrap_or(end);
    state.set_choices(BEFORE, choices);
    state.set_choice(BEFORE, next);
    state.set_flag(COPY, false);
    state.settle();
    Live::Ready(())
}

fn move_commit(state: &State, target: &Target) -> Result<Commit, String> {
    let (to, from, before) = state.choice(BEFORE)
        .and_then(|value| {
            let mut parts = value.splitn(3, '/');
            let to = parts.next()?.parse::<u32>().ok()?;
            let from = parts.next()?.parse::<u32>().ok()?;
            Some((to, from, parse_sheet(parts.next()?)))
        })
        .ok_or("Choose the sheet to move the selected sheet before.")?;
    if state.flag(COPY) == Some(true) {
        return Ok(Commit::Edit(target.batch("Copy Sheet", ModelChange::CopySheet { sheet: target.sheet, before })));
    }
    if to == from {
        return Ok(Commit::Nothing);
    }
    Ok(Commit::Edit(target.batch("Move Sheet", ModelChange::MoveSheet { sheet: target.sheet, position: to })))
}

/// The one-based place `sheet` takes in `order` after it moves before `before` (`None`: to the end).
fn destination(order: &[Sheet], sheet: Sheet, before: Option<Sheet>) -> Option<u32> {
    let rest: Vec<_> = order.iter().copied().filter(|entry| *entry != sheet).collect();
    let to = match before {
        Some(before) if before == sheet => order.iter().position(|entry| *entry == sheet)?,
        Some(before) => rest.iter().position(|entry| *entry == before)?,
        None => rest.len(),
    };
    u32::try_from(to + 1).ok()
}

pub(super) static UNHIDE_FAMILY: Family = Family {
    id: "unhide-sheet",
    command: UNHIDE,
    label: "Unhide",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::sheet,
    spec: |_| Spec {
        id: "unhide-sheet",
        title: "Unhide",
        accept: "OK",
        tabs: vec![Tab {
            id: "unhide-sheet",
            label: "Unhide",
            fields: vec![Field::new(HIDDEN, "&Unhide sheet:", Kind::List(Vec::new(), 8))],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some(book) = session.summary() else { return Live::Loading };
        let hidden: Vec<_> = book.sheets.iter().filter(|entry| entry.can_unhide())
            .map(|entry| Choice::new(sheet_value(entry.sheet), entry.name.clone())).collect();
        let first = hidden.first().map(|choice| choice.value.clone());
        state.set_choices(HIDDEN, hidden);
        if let Some(first) = first {
            state.set_choice(HIDDEN, first);
        }
        state.settle();
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| {
        let sheet = state.choice(HIDDEN).and_then(parse_sheet).ok_or("Choose a sheet to unhide.")?;
        Ok(Commit::Edit(target.batch("Unhide Sheet", ModelChange::SetSheetHidden { sheet, hidden: false })))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// Tab Color. It colors every sheet of the group when several sheets are selected.
pub(super) static TAB_COLOR_FAMILY: Family = Family {
    id: "tab-color",
    command: TAB_COLOR,
    label: "Tab Color",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::sheet,
    spec: |_| Spec {
        id: "tab-color",
        title: "Tab Color",
        accept: "OK",
        tabs: vec![Tab {
            id: "tab-color",
            label: "Tab Color",
            fields: vec![Field::new(COLOR, "Color", Kind::Palette { none: "No Color", theme: Vec::new() })],
        }],
    },
    begin: |session, _| {
        end_palette(session);
        session.local::<Reading>().0.set(Some(session.watch(query::PaletteOf {})));
    },
    poll: color_poll,
    end: end_palette,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: color_commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PaletteOf>>>);

fn end_palette(session: Session) {
    let reading = session.local::<Reading>().0;
    if let Some(watch) = reading.get_untracked() {
        session.unwatch(watch);
    }
    reading.set(None);
}

fn color_value(color: &PaletteColor, rgb: &str) -> String {
    match color {
        PaletteColor::Theme { index, tint } => format!("theme:{index}:{tint}:{rgb}"),
        PaletteColor::Rgb(rgb) => rgb.clone(),
    }
}

fn parse_color(value: &str) -> Option<PaletteColor> {
    let Some(theme) = value.strip_prefix("theme:") else {
        return Some(PaletteColor::Rgb(value.to_owned()));
    };
    let mut parts = theme.split(':');
    Some(PaletteColor::Theme { index: parts.next()?.parse().ok()?, tint: parts.next()?.parse().ok()? })
}

fn color_poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Reading>().0.get() else { return Live::Idle };
    let palette = match session.read(watch) {
        Live::Ready(answer) => answer.body,
        Live::Refused(reason) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    let Some(book) = session.summary() else { return Live::Loading };
    let grouped = session.selection().map(|selection| selection.grouped).unwrap_or_default();
    let sheets = if grouped.contains(&target.sheet) { grouped } else { vec![target.sheet] };
    let color = |sheet: &Sheet| book.sheets.iter().find(|entry| entry.sheet == *sheet)
        .map(|entry| entry.tab_color.as_ref().map_or_else(|| "none".to_owned(), |tab| color_value(&tab.color, &tab.rgb)));
    let Some(first) = color(&sheets[0]) else {
        return Live::Refused(Refusal::Invalid { reason: "The sheet is unavailable.".into() });
    };
    state.set_choices(COLOR, palette.rows.into_iter().flatten()
        .map(|swatch| Choice::new(color_value(&swatch.color, &swatch.rgb), swatch.name)).collect());
    // Sheets of different colors show none chosen.
    if sheets.iter().all(|sheet| color(sheet).as_ref() == Some(&first)) {
        state.set_choice(COLOR, first);
    }
    state.settle();
    Live::Ready(())
}

fn color_commit(state: &State, target: &Target) -> Result<Commit, String> {
    let Some(value) = state.choice(COLOR).filter(|_| state.changed(COLOR)) else { return Ok(Commit::Nothing) };
    let color = match value {
        "none" => None,
        value => Some(parse_color(value).ok_or("Choose a color.")?),
    };
    // The session gives the color to every sheet of the group.
    Ok(Commit::Edit(target.batch("Tab Color", ModelChange::SetTabColor { sheet: target.sheet, color })))
}

pub fn commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(view, DELETE, "Delete Sheet", &[], move |_| {
            let target = Target::sheet(session)?;
            session.submit(target.batch("Delete Sheet", ModelChange::DeleteSheet {
                sheet: target.sheet, confirmed: false,
            }));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, HIDE, "Hide Sheet", &[], move |_| {
            let target = Target::sheet(session)?;
            session.submit(target.batch("Hide Sheet", ModelChange::SetSheetHidden { sheet: target.sheet, hidden: true }));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, SELECT_ALL, "Select All Sheets", &[], move |_| {
            let book = session.summary().ok_or("The workbook is unavailable.")?;
            let sheets: Vec<_> = book.sheets.iter().filter(|entry| entry.visible && entry.worksheet)
                .map(|entry| entry.sheet).collect();
            session.group_worksheets(if sheets.len() < 2 { Vec::new() } else { sheets });
            Ok(())
        })
        .when("mode:ready"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_moves_before_the_chosen_sheet_or_to_the_end() {
        let [a, b, c] = [Sheet(0, 1), Sheet(1, 1), Sheet(2, 1)];
        let order = [a, b, c];
        assert_eq!(destination(&order, a, Some(c)), Some(2));
        assert_eq!(destination(&order, a, None), Some(3));
        assert_eq!(destination(&order, c, Some(a)), Some(1));
        assert_eq!(destination(&order, a, Some(b)), Some(1));
        assert_eq!(destination(&order, c, None), Some(3));
        assert_eq!(destination(&order, b, Some(b)), Some(2));
    }
}
