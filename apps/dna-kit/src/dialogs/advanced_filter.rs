//! Advanced Filter: the rows of a list that meet a range of criteria, shown in place or copied elsewhere.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Watch};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{Change, ModelChange, WorkbookId, query};
use leptos::prelude::*;

const ACTION: FieldId = "advanced-filter.action";
const LIST: FieldId = "advanced-filter.list";
const CRITERIA: FieldId = "advanced-filter.criteria";
const TO: FieldId = "advanced-filter.to";
const UNIQUE: FieldId = "advanced-filter.unique";
const COPY: &str = "copy";

/// The lists that were filtered in place, whose rows Clear shows again. The window keeps them.
#[derive(Clone, Copy, Default)]
pub struct FilteredLists(pub RwSignal<Vec<(WorkbookId, Area)>>);

impl FilteredLists {
    /// Takes the list on the sheet out.
    pub fn take(self, workbook: WorkbookId, sheet: Sheet) -> Option<Area> {
        self.0.try_update(|lists| {
            let place = lists.iter().position(|(book, list)| *book == workbook && Sheet(list.0.0, list.0.1) == sheet)?;
            Some(lists.remove(place).1)
        })?
    }
}

pub(super) static FAMILY: Family = Family {
    id: "advanced-filter",
    command: "classic.advanced-filter",
    label: "Advanced Filter",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        let target = Target::selection(session)?;
        if target.areas.len() != 1 {
            return Err("Select one cell or one range of the list.".into());
        }
        Ok(target)
    },
    spec: |_| Spec {
        id: "advanced-filter",
        title: "Advanced Filter",
        accept: "OK",
        tabs: vec![Tab {
            id: "advanced-filter",
            label: "Advanced Filter",
            fields: vec![
                Field::new(ACTION, "Action", Kind::Options(vec![
                    Choice::new("in-place", "&Filter the list, in-place"),
                    Choice::new(COPY, "C&opy to another location"),
                ])),
                Field::new(LIST, "&List range:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(CRITERIA, "&Criteria range:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(TO, "Copy &to:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(UNIQUE, "Unique &records only", Kind::Check),
            ],
        }],
    },
    // The host finds the list around a single cell, as it does for Remove Duplicates.
    begin: |session, target| {
        let watch = session.watch(query::DuplicatesIn { selected: target.areas[0], columns: Vec::new(), header: Some(true) });
        session.local::<Local>().0.set(Some(watch));
    },
    poll: |session, _, state: &mut State| {
        let Some(watch) = session.local::<Local>().0.get() else { return Live::Loading };
        let list = match session.read(watch) {
            Live::Ready(answer) => super::absolute_area(answer.body.area),
            // The list can be typed.
            Live::Refused(_) => String::new(),
            _ => return Live::Loading,
        };
        state.set_choice(ACTION, "in-place");
        state.set_text(LIST, list);
        state.set_flag(UNIQUE, false);
        Live::Ready(())
    },
    end: |session| {
        if let Some(watch) = session.local::<Local>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: |state, field| field != TO || state.choice(ACTION) == Some(COPY),
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |_, _, _| {},
    commit: |state, target| {
        let range = |field| state.area(field, target.sheet).ok_or_else(|| "Reference isn't valid.".to_owned());
        let list = range(LIST)?;
        let criteria = if state.text(CRITERIA).trim().is_empty() { None } else { Some(range(CRITERIA)?) };
        let to = if state.choice(ACTION) == Some(COPY) { Some(range(TO)?) } else { None };
        let unique = state.flag(UNIQUE) == Some(true);
        Ok(Commit::Edit(target.batch("Advanced Filter", ModelChange::AdvancedFilter { list, criteria, to, unique })))
    },
    done: |session, target, commit| {
        if let Commit::Edit(batch) = commit
            && let [Change::Model(ModelChange::AdvancedFilter { list, to: None, .. })] = batch.changes[..]
        {
            let lists = session.mounted::<FilteredLists>();
            lists.take(target.workbook, target.sheet);
            lists.0.update(|lists| lists.push((target.workbook, list)));
        }
    },
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local(RwSignal<Option<Watch<query::DuplicatesIn>>>);
