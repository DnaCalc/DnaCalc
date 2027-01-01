//! The cells of the ActiveX controls on sheets: the one that keeps a control's value, and those of its list. The document
//! model has no place for them, so what renames or removes a worksheet or a defined name there doesn't reach their text.
//! Each text says instead what it meant when it was written, and is read as that is called now: after Undo it is right
//! again by itself.
use crate::{HostState, HostSession};
use calc_doc::{ActiveXChanges, ActiveXPlace, ControlCells, SheetActiveXControl};
use calc_doc_model::{ModelRoot, NameScope};
use calc_value::{SheetId, workbook_names_equal};
use std::{hash::{Hash, Hasher}, sync::Arc};

/// See [`HostState::active_x_cells_state`].
#[derive(Clone, Debug)]
pub struct ActiveXCellsState {
    edits: usize,
    last: Option<calc_doc_model::AxisEdit>,
    sheets: Vec<(SheetId, calc_doc_model::SheetName)>,
    names: u64,
    changes: Arc<ActiveXChanges>,
}

impl PartialEq for ActiveXCellsState {
    fn eq(&self, other: &Self) -> bool {
        (self.edits, self.last, self.names, &self.sheets) == (other.edits, other.last, other.names, &other.sheets)
            && Arc::ptr_eq(&self.changes, &other.changes)
    }
}

/// The sheet of `text` as written, with its `!`, and the rest.
fn split(text: &str) -> (&str, &str) {
    text.split_at(text.rfind('!').map_or(0, |at| at + 1))
}

/// The worksheet of `model` that the qualifier `written` names. A sheet of another workbook is none.
fn sheet_named(model: &ModelRoot, written: &str) -> Option<SheetId> {
    let name = written.strip_suffix('!')?;
    let plain = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map(|name| name.replace("''", "'"));
    let name = plain.as_deref().unwrap_or(name);
    model.sheets().iter().find(|entry| workbook_names_equal(&entry.name().text().to_string_lossy(), name)).map(|entry| entry.id())
}

/// `text`, written for a control on `sheet` after `edits` row and column edits, with what it means in `model`.
fn bound(model: &ModelRoot, sheet: SheetId, text: String, edits: usize) -> ControlCells {
    let (written, rest) = split(&text);
    let named = sheet_named(model, written);
    let table = model.definitions().name_table();
    let node = (written.is_empty() || named.is_some())
        .then(|| table.lookup(NameScope::Sheet(named.unwrap_or(sheet)), rest).or_else(|| table.lookup(NameScope::Workbook, rest)))
        .flatten();
    let name = node.map(|node| node.origin());
    ControlCells { text, edits, sheet: named, name }
}

/// The text of `cells` with its worksheet and its name as `model` calls them.
fn called_now(model: &ModelRoot, cells: &ControlCells) -> String {
    let (written, rest) = split(&cells.text);
    let table = model.definitions().name_table();
    let name = cells.name.and_then(|origin| table.nodes().find(|node| node.origin() == origin));
    let rest = name.map_or(rest, |node| &node.definition().name);
    let Some(sheet) = cells.sheet else { return format!("{written}{rest}") };
    match model.sheet_by_id(sheet) {
        None => format!("#REF!{rest}"),
        Some(_) if sheet_named(model, written) == Some(sheet) => format!("{written}{rest}"),
        Some(entry) => format!("{}!{rest}", calc_fml::reference::format_sheet_qualifier(&entry.name().text().to_string_lossy())),
    }
}

impl HostState {
    /// `text` as an ActiveX control on `sheet` keeps it from now on.
    pub(crate) fn control_cells(&self, sheet: SheetId, text: String) -> ControlCells {
        bound(self.model(), sheet, text, self.axis_edits.len())
    }

    /// The cells of the control `saved` of `sheet` as they are kept: what the session set, or the file's.
    fn kept_cells(&self, sheet: SheetId, saved: &SheetActiveXControl) -> [ControlCells; 2] {
        let place = self.active_x_place(sheet, saved.id);
        let kept = |set: Option<&ControlCells>, file: &String| {
            set.cloned().unwrap_or_else(|| bound(self.loaded().model(), sheet, file.clone(), 0))
        };
        [
            kept(place.and_then(|place| place.linked_cell.as_ref()), &saved.linked_cell),
            kept(place.and_then(|place| place.list_fill_range.as_ref()), &saved.list_fill_range),
        ]
    }

    /// The text of `cells`, which a control on `sheet` has, as it is now.
    fn cells_now(&self, sheet: SheetId, cells: &ControlCells) -> String {
        fixed_reference(&called_now(self.model(), cells), |text| self.reference_since(cells.edits, text, sheet))
    }

    /// The cell that keeps the value of the ActiveX control `saved` of `sheet`, and the cells of its list, as they are now.
    pub fn active_x_cells(&self, sheet: SheetId, saved: &SheetActiveXControl) -> [String; 2] {
        self.kept_cells(sheet, saved).map(|cells| self.cells_now(sheet, &cells))
    }

    /// Equal as long as [`Self::active_x_cells`] gives the same: the rows and columns inserted or deleted, what the sheets
    /// and names are called, and what code changed of the controls.
    pub fn active_x_cells_state(&self) -> ActiveXCellsState {
        ActiveXCellsState {
            edits: self.axis_edits.len(),
            last: self.axis_edits.last().copied(),
            sheets: self.model().sheets().iter().map(|entry| (entry.id(), entry.name().clone())).collect(),
            names: self.model().definitions().name_table().version(),
            changes: self.active_x.clone(),
        }
    }

    /// Another number after an edit that can change what a control's cells are called: of rows and columns, or the name of a
    /// sheet or a defined name. Cheap enough to ask at every write of a macro.
    pub(crate) fn cells_meant(&self) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        (self.axis_edits.len(), self.model().definitions().name_table().version()).hash(&mut hash);
        for entry in self.model().sheets() {
            (entry.id(), entry.name().text().utf16_code_units()).hash(&mut hash);
        }
        hash.finish()
    }

    /// The changed ActiveX controls with their cells as they are now. Those of the file whose sheet or name has another
    /// name are among them.
    pub(crate) fn active_x_to_save(&self) -> Arc<ActiveXChanges> {
        let mut active_x = self.active_x.clone();
        for entry in self.model().sheets() {
            let sheet = entry.id();
            // The file's package is read only for a sheet that has such controls.
            if !self.shapes(sheet).iter().any(|shape| shape.kept.as_deref() == Some("ActiveX control")) {
                continue;
            }
            for control in self.active_x_controls(sheet).into_iter().filter(|control| !self.active_x_is_new(sheet, control.id)) {
                let kept = self.active_x_place(sheet, control.id);
                let changed = |set: Option<&ControlCells>, file: &String| {
                    let own = bound(self.loaded().model(), sheet, file.clone(), 0);
                    (set.is_none() && called_now(self.model(), &own) != *file).then_some(own)
                };
                let cell = changed(kept.and_then(|place| place.linked_cell.as_ref()), &control.linked_cell);
                let list = changed(kept.and_then(|place| place.list_fill_range.as_ref()), &control.list_fill_range);
                if cell.is_some() || list.is_some() {
                    let place: &mut ActiveXPlace = Arc::make_mut(&mut active_x).places.entry((sheet, control.id)).or_default();
                    place.linked_cell = cell.or(place.linked_cell.take());
                    place.list_fill_range = list.or(place.list_fill_range.take());
                }
            }
        }
        if active_x.places.values().any(|place| place.linked_cell.is_some() || place.list_fill_range.is_some()) {
            for ((sheet, _), place) in &mut Arc::make_mut(&mut active_x).places {
                for held in [&mut place.linked_cell, &mut place.list_fill_range].into_iter().flatten() {
                    held.text = self.cells_now(*sheet, held);
                }
            }
        }
        active_x
    }
}

/// Has the controls of the sheets `came`, copied together from `source`, keep their values in and take their lists from
/// those sheets here.
pub(crate) fn read_each_other(session: &mut HostSession, source: &HostState, came: &[crate::sparklines::Came]) {
    for sheet in came {
        // The copies were made in the order of the controls they are copies of.
        let copies = session.host().active_x_controls(sheet.here);
        for (own, copy) in source.active_x_controls(sheet.there).iter().zip(copies) {
            let here = source.active_x_cells(sheet.there, own).map(|text| {
                let (written, rest) = split(&text);
                let there = sheet_named(source.model(), written)?;
                let name = &came.iter().find(|came| came.there == there)?.name;
                let text = format!("{}!{rest}", calc_fml::reference::format_sheet_qualifier(name));
                Some(session.host().control_cells(sheet.here, text))
            });
            let [cell, list] = here;
            if cell.is_none() && list.is_none() {
                continue;
            }
            let mut place = session.host().active_x_place(sheet.here, copy.id).cloned().unwrap_or_default();
            place.linked_cell = cell.or(place.linked_cell);
            place.list_fill_range = list.or(place.list_fill_range);
            session.set_active_x_place(sheet.here, copy.id, place);
        }
    }
}

/// What `moved` makes of a cell or range that a control is linked to. `C4` means that very cell there, not one relative to
/// another cell as in a name, so it is moved as `$C$4`; it stays written as it was.
fn fixed_reference(text: &str, moved: impl Fn(&str) -> String) -> String {
    let start = text.rfind('!').map_or(0, |at| at + 1);
    let corner = |corner: &str| {
        let letters = corner.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (column, row) = corner.split_at(letters);
        ((1..=3).contains(&letters) && !row.is_empty() && row.bytes().all(|byte| byte.is_ascii_digit())).then(|| format!("${column}${row}"))
    };
    match text[start..].split(':').map(corner).collect::<Option<Vec<_>>>() {
        Some(corners) => {
            let now = moved(&format!("{}{}", &text[..start], corners.join(":")));
            let start = now.rfind('!').map_or(0, |at| at + 1);
            format!("{}{}", &now[..start], now[start..].replace('$', ""))
        }
        None => moved(text),
    }
}
