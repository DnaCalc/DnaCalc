//! The PivotTable at the active cell, and what the field list makes of its fields.

use std::sync::Arc;

use calc_skin::{PivotArrangement, PivotFacts, PivotPlace, PivotSummary, PivotValue};
use leptos::prelude::*;

/// The PivotTable that has the active cell. The worksheet keeps it.
#[derive(Clone, Copy)]
pub struct ActivePivot(pub RwSignal<Option<Arc<PivotFacts>>>);

impl Default for ActivePivot {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// The field list opens by itself with a PivotTable, as Excel's does, until its Close button or the ribbon's Field List
/// closes it. Then it stays closed until the ribbon opens it.
#[derive(Clone, Copy)]
pub struct FieldListDisplay {
    pub wanted: RwSignal<bool>,
    /// The view whose worksheet has the active PivotTable.
    pub view: RwSignal<Option<calc_skin::ViewId>>,
}

impl Default for FieldListDisplay {
    fn default() -> Self {
        Self { wanted: RwSignal::new(true), view: RwSignal::new(None) }
    }
}

impl FieldListDisplay {
    pub fn beside(&self, view: &calc_skin::ViewId) -> bool {
        self.wanted.get() && self.view.with(|own| own.as_ref() == Some(view))
    }
}

/// The four areas under the list of fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldArea {
    Filters,
    Columns,
    Rows,
    Values,
}

impl FieldArea {
    pub const ALL: [Self; 4] = [Self::Filters, Self::Columns, Self::Rows, Self::Values];

    pub fn label(self) -> &'static str {
        match self {
            Self::Filters => "Filters",
            Self::Columns => "Columns",
            Self::Rows => "Rows",
            Self::Values => "Values",
        }
    }
}

/// One entry of an area, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub area: FieldArea,
    pub at: usize,
}

/// What is dragged or moved: a field of the list, or an entry of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Field(u32),
    Slot(Slot),
}

fn places(held: &PivotArrangement, area: FieldArea) -> &[PivotPlace] {
    match area {
        FieldArea::Columns => &held.columns,
        FieldArea::Rows => &held.rows,
        FieldArea::Filters | FieldArea::Values => &[],
    }
}

/// How many entries an area has.
pub fn count(held: &PivotArrangement, area: FieldArea) -> usize {
    match area {
        FieldArea::Filters => held.filters.len(),
        FieldArea::Values => held.values.len(),
        FieldArea::Columns | FieldArea::Rows => places(held, area).len(),
    }
}

/// What an entry stands for: a field, or with none the names of the values.
pub fn entry(held: &PivotArrangement, slot: Slot) -> Option<Option<u32>> {
    match slot.area {
        FieldArea::Filters => held.filters.get(slot.at).map(|field| Some(*field)),
        FieldArea::Values => held.values.get(slot.at).map(|value| Some(value.field)),
        FieldArea::Columns | FieldArea::Rows => places(held, slot.area).get(slot.at).map(|place| match place {
            PivotPlace::Field(field) => Some(*field),
            PivotPlace::Values => None,
        }),
    }
}

/// Whether the field stands in one of the areas.
pub fn placed(held: &PivotArrangement, field: u32) -> bool {
    held.filters.contains(&field) || held.values.iter().any(|value| value.field == field)
        || held.rows.iter().chain(&held.columns).any(|place| *place == PivotPlace::Field(field))
}

/// The ways a value field sums up its records, in Excel's order: each with its id here, and its label.
pub const SUMMARIES: [(PivotSummary, &str, &str); 11] = [
    (PivotSummary::Sum, "sum", "Sum"),
    (PivotSummary::Count, "count", "Count"),
    (PivotSummary::Average, "average", "Average"),
    (PivotSummary::Max, "max", "Max"),
    (PivotSummary::Min, "min", "Min"),
    (PivotSummary::Product, "product", "Product"),
    (PivotSummary::CountNumbers, "count-numbers", "Count Numbers"),
    (PivotSummary::StdDev, "stddev", "StdDev"),
    (PivotSummary::StdDevP, "stddevp", "StdDevp"),
    (PivotSummary::Var, "var", "Var"),
    (PivotSummary::VarP, "varp", "Varp"),
];

pub fn summary_name(summary: PivotSummary) -> &'static str {
    SUMMARIES.iter().find(|(own, ..)| *own == summary).map(|(.., label)| *label).unwrap_or_default()
}

/// The caption Excel gives a value field.
pub fn automatic_caption(facts: &PivotFacts, summary: PivotSummary, field: u32) -> String {
    let name = facts.fields.get(field as usize).map(|field| field.source_name()).unwrap_or_default();
    format!("{} of {name}", summary_name(summary))
}

fn new_value(facts: &PivotFacts, field: u32) -> PivotValue {
    let numeric = facts.fields.get(field as usize).is_some_and(|field| field.numeric);
    PivotValue { held: None, field, summary: if numeric { PivotSummary::Sum } else { PivotSummary::Count }, caption: String::new() }
}

/// Two or more values need a place for their names, which is the end of the columns when they become two. One has none.
fn settled(mut held: PivotArrangement) -> PivotArrangement {
    let is_names = |place: &PivotPlace| *place == PivotPlace::Values;
    if held.values.len() < 2 {
        held.rows.retain(|place| !is_names(place));
        held.columns.retain(|place| !is_names(place));
    } else if !held.rows.iter().chain(&held.columns).any(is_names) {
        held.columns.push(PivotPlace::Values);
    }
    held
}

/// A click on the box of a field in the list. A ticked one goes to the values when it holds numbers, and to the rows
/// otherwise (Microsoft, "Use the Field List to arrange fields in a PivotTable"); one that is taken off leaves every
/// area.
pub fn ticked(facts: &PivotFacts, field: u32, on: bool) -> PivotArrangement {
    let held = &facts.arrangement;
    if on {
        let numeric = facts.fields.get(field as usize).is_some_and(|field| field.numeric);
        let area = if numeric { FieldArea::Values } else { FieldArea::Rows };
        return moved(facts, Moved::Field(field), Slot { area, at: count(held, area) }).unwrap_or_else(|| held.clone());
    }
    let mut next = held.clone();
    next.filters.retain(|own| *own != field);
    next.values.retain(|value| value.field != field);
    next.rows.retain(|place| *place != PivotPlace::Field(field));
    next.columns.retain(|place| *place != PivotPlace::Field(field));
    settled(next)
}

/// Takes one entry out of its area. Without the names of the values there are no values.
pub fn removed(facts: &PivotFacts, slot: Slot) -> Option<PivotArrangement> {
    let held = &facts.arrangement;
    let entry = entry(held, slot)?;
    let mut next = held.clone();
    match slot.area {
        FieldArea::Filters => { next.filters.remove(slot.at); }
        FieldArea::Values => { next.values.remove(slot.at); }
        FieldArea::Rows => { next.rows.remove(slot.at); }
        FieldArea::Columns => { next.columns.remove(slot.at); }
    }
    if entry.is_none() {
        next.values.clear();
    }
    Some(settled(next))
}

/// Puts what is moved before the entry `to`, or at the end of its area. None where it cannot go there or stands there
/// already. A field is in one of the rows, the columns and the filters; it can be in the values besides, and there
/// more than once. The names of the values go only to the rows or the columns.
pub fn moved(facts: &PivotFacts, what: Moved, to: Slot) -> Option<PivotArrangement> {
    let held = &facts.arrangement;
    let mut next = held.clone();
    let mut at = to.at.min(count(held, to.area));
    let field = match what {
        Moved::Field(field) => Some(field),
        Moved::Slot(slot) => entry(held, slot)?,
    };
    if let (Moved::Slot(Slot { area: FieldArea::Values, at: from }), FieldArea::Values) = (what, to.area) {
        let value = next.values.remove(from);
        next.values.insert(if from < at { at - 1 } else { at }, value);
        return (next != *held).then_some(next);
    }
    let Some(field) = field else {
        let names = |place: &PivotPlace| *place == PivotPlace::Values;
        for (area, places) in [(FieldArea::Rows, &mut next.rows), (FieldArea::Columns, &mut next.columns)] {
            if let Some(from) = places.iter().position(names) {
                places.remove(from);
                at -= usize::from(area == to.area && from < at);
            }
        }
        match to.area {
            FieldArea::Rows => next.rows.insert(at, PivotPlace::Values),
            FieldArea::Columns => next.columns.insert(at, PivotPlace::Values),
            FieldArea::Filters | FieldArea::Values => return None,
        }
        return (next != *held).then_some(next);
    };
    if to.area == FieldArea::Values {
        // From the rows, the columns or the filters it moves over; from the list it is one more.
        if let Moved::Slot(slot) = what {
            next = removed(facts, slot)?;
        }
        next.values.insert(at, new_value(facts, field));
        return Some(settled(next));
    }
    if let Moved::Slot(slot @ Slot { area: FieldArea::Values, .. }) = what {
        next = removed(facts, slot)?;
    }
    let own = PivotPlace::Field(field);
    let mut take = |area: FieldArea, from: Option<usize>| at -= usize::from(area == to.area && from.is_some_and(|from| from < at));
    take(FieldArea::Filters, next.filters.iter().position(|held| *held == field));
    take(FieldArea::Rows, next.rows.iter().position(|held| *held == own));
    take(FieldArea::Columns, next.columns.iter().position(|held| *held == own));
    next.filters.retain(|held| *held != field);
    next.rows.retain(|held| *held != own);
    next.columns.retain(|held| *held != own);
    match to.area {
        FieldArea::Filters => next.filters.insert(at.min(next.filters.len()), field),
        FieldArea::Rows => next.rows.insert(at.min(next.rows.len()), own),
        FieldArea::Columns => next.columns.insert(at.min(next.columns.len()), own),
        FieldArea::Values => return None,
    }
    let next = settled(next);
    (next != *held).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::PivotFieldFacts;
    use calc_skin::grid::{Area, Key};

    /// Region, Product and Amount, where Amount holds numbers.
    fn facts(arrangement: PivotArrangement) -> PivotFacts {
        let fields = ["Region", "Product", "Amount"].map(|name| PivotFieldFacts { name: name.into(), numeric: name == "Amount", filtered: false, source: None, formula: None, settings: Default::default() });
        PivotFacts {
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 20, 3)), source: None, fields: fields.to_vec(), arrangement, style: None, options: Vec::new(), settings: Default::default(), fixed: None,
        }
    }

    /// The arrangement in letters: filters / columns / rows / values, with V for the names of the values.
    fn read(held: &PivotArrangement) -> String {
        let field = |field: u32| ["R", "P", "A"][field as usize].to_owned();
        let places = |places: &[PivotPlace]| places.iter().map(|place| match place {
            PivotPlace::Field(own) => field(*own),
            PivotPlace::Values => "V".into(),
        }).collect::<String>();
        let values: String = held.values.iter().map(|value| format!("{}{}", summary_name(value.summary).to_lowercase(), field(value.field))).collect();
        format!("{}/{}/{}/{values}", held.filters.iter().map(|own| field(*own)).collect::<String>(), places(&held.columns), places(&held.rows))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_ticked_field_goes_to_the_rows_or_the_values_and_the_names_of_two_values_to_the_columns() {
        let mut held = facts(PivotArrangement::default());
        let mut tick = |field, on| {
            held.arrangement = ticked(&held, field, on);
            read(&held.arrangement)
        };
        assert_eq!(tick(2, true), "///sumA");
        assert_eq!(tick(1, true), "//P/sumA");
        assert_eq!(tick(0, true), "//PR/sumA");
        assert_eq!(tick(1, false), "//R/sumA");
        let again = moved(&held, Moved::Field(1), Slot { area: FieldArea::Values, at: 9 }).unwrap();
        assert_eq!(read(&again), "/V/R/sumAcountP");
        held.arrangement = again;
        assert_eq!(read(&ticked(&held, 1, false)), "//R/sumA");
        assert_eq!(read(&removed(&held, Slot { area: FieldArea::Columns, at: 0 }).unwrap()), "//R/");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__an_entry_moves_within_its_area_and_to_the_others() {
        let field = PivotPlace::Field;
        let value = |field, summary| PivotValue { held: Some(0), field, summary, caption: "Own".into() };
        let held = facts(PivotArrangement {
            rows: vec![field(0), field(1)],
            columns: vec![PivotPlace::Values],
            filters: Vec::new(),
            values: vec![value(2, PivotSummary::Sum), value(2, PivotSummary::Max)],
        });
        let go = |from: (FieldArea, usize), to: (FieldArea, usize)| {
            moved(&held, Moved::Slot(Slot { area: from.0, at: from.1 }), Slot { area: to.0, at: to.1 }).map(|next| read(&next))
        };
        use FieldArea::{Columns, Filters, Rows, Values};
        assert_eq!(go((Rows, 1), (Rows, 0)).unwrap(), "/V/PR/sumAmaxA");
        assert_eq!(go((Rows, 0), (Rows, 2)).unwrap(), "/V/PR/sumAmaxA");
        assert_eq!(go((Rows, 0), (Rows, 1)), None, "it stands there already");
        assert_eq!(go((Rows, 0), (Columns, 0)).unwrap(), "/RV/P/sumAmaxA");
        assert_eq!(go((Rows, 1), (Filters, 0)).unwrap(), "P/V/R/sumAmaxA");
        assert_eq!(go((Columns, 0), (Rows, 1)).unwrap(), "//RVP/sumAmaxA");
        assert_eq!(go((Columns, 0), (Filters, 0)), None, "the names of the values are no filter");
        assert_eq!(go((Values, 1), (Values, 0)).unwrap(), "/V/RP/maxAsumA");
        assert_eq!(go((Values, 1), (Rows, 0)).unwrap(), "//ARP/sumA");
        assert_eq!(go((Rows, 0), (Values, 2)).unwrap(), "/V/P/sumAmaxAcountR");
    }
}
