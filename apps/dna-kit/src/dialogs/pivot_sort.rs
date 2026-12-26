//! More Sort Options of a PivotTable: from a filter arrow or a label the order of a field's items, by their labels or by a
//! value field, and from a value the window Sort By Value.

use crate::dialog::piece::{Piece, about, known};
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{FilterContent, ModelChange, PivotSort, PivotValueSort, query::PivotFilterChoices};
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

pub const SORT_BY_VALUE: &str = "classic.pivot-sort-by-value";
const VALUE_ORDER: FieldId = "pivot-value-sort.order";
const DIRECTION: FieldId = "pivot-value-sort.direction";
const SUMMARY: FieldId = "pivot-value-sort.summary";

/// The number that the window sorts from.
#[derive(Clone)]
pub struct ByValue {
    pub target: Target,
    /// The name of its value field.
    pub value: String,
    /// The directions, each with the name of the field that it sorts.
    pub ways: Vec<(String, PivotValueSort)>,
}

#[derive(Clone, Copy, Default)]
pub struct OpenValue(pub RwSignal<Option<ByValue>>);

/// Excel's window of 16.0.20729 (dc-2y7n7).
pub static BY_VALUE: Family = Family {
    id: "pivot-sort-by-value",
    command: SORT_BY_VALUE,
    label: "Sort By Value",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        let target = Target::selection(session)?;
        session.local::<OpenValue>().0
            .with_untracked(|open| open.as_ref().filter(|open| open.target == target).map(|open| open.target.clone()))
            .ok_or_else(|| "Select a value of a PivotTable, and choose Sort and then More Sort Options there.".into())
    },
    spec: |_| Spec {
        id: "pivot-sort-by-value",
        title: "Sort By Value",
        accept: "OK",
        tabs: vec![Tab {
            id: "sort",
            label: "Sort",
            fields: vec![
                Field::new(VALUE_ORDER, "Sort options", Kind::Options(vec![
                    Choice::new("ascending", "&Smallest to Largest"),
                    Choice::new("descending", "&Largest to Smallest"),
                ])),
                Field::new(DIRECTION, "Sort direction", Kind::Options(vec![Choice::new("down", "&Top to Bottom")])),
                Field::new(SUMMARY, "", Kind::Own(&SUMMED)).in_group("Summary"),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| session.local::<OpenValue>().0.with_untracked(|open| {
        let Some(ByValue { ways, .. }) = open else { return Live::Loading };
        state.set_choices(DIRECTION, ways.iter().map(|(_, way)| {
            if way.across { Choice::new("across", "Left to &Right") } else { Choice::new("down", "&Top to Bottom") }
        }).collect());
        // The direction that is sorted now, else the first.
        if let Some((_, way)) = ways.iter().find(|(_, way)| way.sorted.is_some()).or(ways.first()) {
            state.set_choice(DIRECTION, if way.across { "across" } else { "down" });
            state.set_choice(VALUE_ORDER, if way.sorted == Some(true) { "descending" } else { "ascending" });
        }
        state.settle();
        Live::Ready(())
    }),
    end: Family::no_end,
    enabled: |_, _| true,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |state, target| {
        let change = ModelChange::SortPivotFrom {
            at: target.active,
            descending: state.choice(VALUE_ORDER) == Some("descending"),
            across: state.choice(DIRECTION) == Some("across"),
        };
        Ok(Commit::Edit(target.batch(LABEL, change)))
    },
    done: Family::no_done,
    modal: true,
};

/// What the choices do, in Excel's words.
fn summary(open: &ByValue, descending: bool, across: bool) -> String {
    let Some((field, way)) = open.ways.iter().find(|(_, way)| way.across == across) else { return String::new() };
    let order = if descending { "descending" } else { "ascending" };
    let says = format!("Sort {field} by {} in {order} order", open.value);
    if way.items.is_empty() {
        return says;
    }
    format!("{says} using values in this {}:\n{}", if across { "row" } else { "column" }, way.items.join(" - "))
}

static SUMMED: Own = Own::drawn(|session| {
    let mut piece = Piece::default();
    let chosen = |field, value| dialog::read(session, |state| state.choice(field) == Some(value)).unwrap_or(false);
    let says = session.local::<OpenValue>().0
        .with(|open| open.as_ref().map(|open| summary(open, chosen(VALUE_ORDER, "descending"), chosen(DIRECTION, "across"))));
    piece.text("says", &says.unwrap_or_default(), 0., 0., false, 240.).marks = known("pivot-sort-summary");
    piece
});

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_summary_says_what_decides_the_order() {
        let at = Key(0, 1, 7, 2);
        let target = Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at };
        let way = |across, items: &[&str]| PivotValueSort { across, items: items.iter().map(|item| (*item).into()).collect(), ..PivotValueSort::default() };
        let open = ByValue { target, value: "Sum of Quantity".into(), ways: vec![("Region".into(), way(false, &[])), ("Year".into(), way(true, &["North"]))] };
        assert_eq!(summary(&open, false, true), "Sort Year by Sum of Quantity in ascending order using values in this row:\nNorth");
        assert_eq!(summary(&open, true, false), "Sort Region by Sum of Quantity in descending order");
    }
}
