//! More Sort Options of a PivotTable's filter arrow: the order of a field's items, by their labels or by a value field.

use crate::dialog::piece::about;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{FilterContent, ModelChange, PivotSort, query::PivotFilterChoices};
use leptos::prelude::*;

pub const SORT: &str = "classic.pivot-sort-options";
/// The entry in the Undo list, also for the menu's own two ways to sort.
pub const LABEL: &str = "Sort";

const NAME: FieldId = "pivot-sort.name";
const ORDER: FieldId = "pivot-sort.order";
const BY: FieldId = "pivot-sort.by";

/// The arrow the dialog works for, with the field it shows.
#[derive(Clone)]
pub struct Arrow {
    pub target: Target,
    pub choices: PivotFilterChoices,
}

#[derive(Clone, Copy, Default)]
pub struct OpenArrow(pub RwSignal<Option<Arrow>>);

/// What sorting up and sorting down are called for these items, and what is said between the brackets.
pub fn orders(content: FilterContent) -> [(&'static str, &'static str); 2] {
    match content {
        FilterContent::Text => [("Sort A to Z", "A to Z"), ("Sort Z to A", "Z to A")],
        FilterContent::Number => {
            [("Sort Smallest to Largest", "Smallest to Largest"), ("Sort Largest to Smallest", "Largest to Smallest")]
        }
        FilterContent::Date => {
            [("Sort Oldest to Newest", "Oldest to Newest"), ("Sort Newest to Oldest", "Newest to Oldest")]
        }
    }
}

pub static FAMILY: Family = Family {
    id: "pivot-sort-options",
    command: SORT,
    label: "More Sort Options",
    chords: &[],
    when: "mode:ready && writable",
    target: arrow,
    spec: |_| Spec {
        id: "pivot-sort-options",
        title: "Sort",
        accept: "OK",
        tabs: vec![Tab {
            id: "sort",
            label: "Sort",
            fields: vec![
                Field::new(NAME, "", Kind::Own(&ABOUT)),
                Field::new(ORDER, "Sort options", Kind::Options(vec![Choice::new("manual", "&Manual")])),
                Field::new(BY, "&By", Kind::DropDown(vec![Choice::new("", "")])),
            ],
        }],
    },
    begin: Family::no_read,
    poll: start,
    end: Family::no_end,
    enabled: |state, field| field != BY || state.choice(ORDER) != Some("manual"),
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: sort,
    done: Family::no_done,
    modal: true,
};

/// Whose items are sorted.
static ABOUT: Own = Own::drawn(|session| {
    let name = session.local::<OpenArrow>().0.with(|arrow| arrow.as_ref().map(|arrow| field_name(&arrow.choices)));
    about("Sort the items of:", &name.unwrap_or_default(), "pivot-sort-field")
});

fn arrow(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    session.local::<OpenArrow>().0
        .with_untracked(|arrow| arrow.as_ref().filter(|arrow| arrow.target == target).map(|arrow| arrow.target.clone()))
        .ok_or_else(|| "Open the filter arrow of a PivotTable's rows or columns and choose this there.".into())
}

fn field_name(choices: &PivotFilterChoices) -> String {
    choices.fields.iter().find(|(field, _)| *field == choices.field).map(|(_, name)| name.clone()).unwrap_or_default()
}

fn start(session: Session, _: &Target, state: &mut State) -> Live<()> {
    session.local::<OpenArrow>().0.with_untracked(|arrow| {
        let Some(Arrow { choices, .. }) = arrow else { return Live::Loading };
        let [(_, up), (_, down)] = orders(choices.content);
        state.set_choices(ORDER, vec![
            Choice::new("manual", "&Manual"),
            Choice::new("ascending", format!("&Ascending ({up})")),
            Choice::new("descending", format!("&Descending ({down})")),
        ]);
        // The value of a choice starts with the field that is sorted.
        let value = |by: Option<u32>| format!("{}:{}", choices.field, by.map(|by| by.to_string()).unwrap_or_default());
        let mut by = vec![Choice::new(value(None), field_name(choices))];
        by.extend((0..).zip(&choices.measures).map(|(index, name)| Choice::new(value(Some(index)), name.clone())));
        state.set_choices(BY, by);
        let (order, by) = match choices.sort.unwrap_or_default() {
            PivotSort::Manual => ("manual", None),
            PivotSort::Sorted { descending, by } => (if descending { "descending" } else { "ascending" }, by),
        };
        state.set_choice(ORDER, order);
        state.set_choice(BY, value(by));
        state.settle();
        Live::Ready(())
    })
}

fn sort(state: &State, target: &Target) -> Result<Commit, String> {
    let (field, by) = state.choice(BY).and_then(|by| by.split_once(':')).ok_or("Open the filter arrow again.")?;
    let field = field.parse().map_err(|_| "Open the filter arrow again.")?;
    let by = by.parse().ok();
    let sort = match state.choice(ORDER) {
        Some("ascending") => PivotSort::Sorted { descending: false, by },
        Some("descending") => PivotSort::Sorted { descending: true, by },
        _ => PivotSort::Manual,
    };
    Ok(Commit::Edit(target.batch(LABEL, ModelChange::SortPivot { at: target.active, field, sort })))
}
