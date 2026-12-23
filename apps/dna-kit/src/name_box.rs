//! What the Name Box shows: the name of the selected cells where they have one, and the list of names to go to.

use crate::Session;
use calc_skin::grid::Area;
use calc_skin::{InventoryItem, InventoryKind, NameScope, SourceRef, query};
use dna_skin_runtime::Live;
use leptos::prelude::*;

/// The workbook's names with their cells, watched for as long as the Name Box is mounted.
#[derive(Clone, Copy)]
pub struct Names {
    session: Session,
    items: Memo<Vec<InventoryItem>>,
}

impl Names {
    pub fn watch(session: Session) -> Self {
        let watch = session.watch(query::Inventory { kinds: vec![InventoryKind::NamedRanges] });
        on_cleanup(move || session.unwatch(watch));
        // The last answer stands until the next one, so that the box does not change back and forth with every edit.
        let items = Memo::new(move |last: Option<&Vec<InventoryItem>>| match session.read(watch) {
            Live::Ready(answer) => answer.body,
            _ => last.cloned().unwrap_or_default(),
        });
        Self { session, items }
    }

    /// The name that stands for exactly the selected cells.
    pub fn of_selection(self) -> Option<String> {
        let SourceRef::Cells { areas, .. } = self.session.selection()?.target else { return None };
        let [area] = areas.as_slice() else { return None };
        self.items.with(|items| name_of(items, *area))
    }

    /// The names that lead to cells, in the order of the alphabet.
    pub fn list(self) -> Vec<String> {
        self.items.with(|items| places(items))
    }
}

/// Of several names for the same cells, the first by the alphabet. A name of another worksheet's own is not one
/// that a person could type here.
fn name_of(items: &[InventoryItem], area: Area) -> Option<String> {
    let sheet = calc_skin::grid::Sheet(area.0.0, area.0.1);
    items
        .iter()
        .filter_map(|item| match item {
            InventoryItem::Name { name, scope, hidden: false, source: Some(source), .. }
                if *source == area && (*scope == NameScope::Workbook || *scope == NameScope::Sheet(sheet)) => Some(name),
            _ => None,
        })
        .min_by_key(|name| name.to_lowercase())
        .cloned()
}

fn places(items: &[InventoryItem]) -> Vec<String> {
    let mut names: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            InventoryItem::Name { name, hidden: false, source: Some(_), .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Key, Sheet};

    fn name(name: &str, scope: NameScope, hidden: bool, source: Option<Area>) -> InventoryItem {
        InventoryItem::Name { scope, name: name.into(), formula: "=1".into(), comment: None, hidden, source }
    }

    #[test]
    fn dc_sei2d__the_name_box_shows_the_name_of_exactly_the_selected_cells() {
        let cell = |row, column| Key(0, 1, row, column);
        let rates = Area(cell(2, 2), cell(3, 2));
        let items = [
            name("Rates", NameScope::Workbook, false, Some(rates)),
            name("fees", NameScope::Workbook, false, Some(rates)),
            name("All", NameScope::Workbook, true, Some(rates)),
            name("Best", NameScope::Sheet(Sheet(1, 1)), false, Some(rates)),
            name("Vat", NameScope::Workbook, false, None),
        ];
        assert_eq!(name_of(&items, rates).as_deref(), Some("fees"));
        assert_eq!(name_of(&items, Area(cell(2, 2), cell(2, 2))), None);
        assert_eq!(places(&items), ["Best", "fees", "Rates"]);
    }
}
