//! Review > Allow Edit Ranges (dc-x8cb5): cells of a protected sheet that may be changed although they are locked, by
//! everyone or with a password. The file keeps them as `protectedRanges`. [`HostState::protection_refuses`] passes
//! over the cells of an open range: one without a password, or one whose password was given since the sheet was
//! protected. Which Windows users need no password is kept from the file and not read.
use crate::sheet_protection::check_password;
use crate::{HostSession, HostState, ProtectionRefusal};
use calc_doc::EditRange;
use calc_doc_model::{AxisChange, AxisEdit, moved_area};
use calc_value::{CellKey, GridArea, SheetId};

/// The ranges of one sheet as they were set, and the row and column edits made until then.
#[derive(Clone, Debug, Default)]
pub(crate) struct HeldRanges {
    ranges: Vec<EditRange>,
    set_after: Vec<AxisEdit>,
}

/// What a range becomes.
#[derive(Clone, Debug)]
pub struct EditRangeTo {
    pub name: String,
    pub areas: Vec<GridArea>,
    pub password: RangePassword,
}

/// The password a changed range has.
#[derive(Clone)]
pub enum RangePassword {
    /// The one it has.
    Kept,
    /// This one; none or empty leaves the range open to everyone.
    Set(Option<String>),
}

impl std::fmt::Debug for RangePassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Kept => "Kept",
            Self::Set(_) => "Set",
        })
    }
}

/// Whether two titles are the same one.
fn same(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

/// A range's title, by the grammar of MS-XLSX 2.6.56.
fn check_name(name: &str) -> Result<(), String> {
    let first = |c: char| c.is_alphabetic() || matches!(c, '_' | '\\');
    let rest = |c: char| first(c) || c.is_numeric() || c.is_whitespace() || matches!(c, '?' | '.');
    let mut letters = name.chars();
    let fits = letters.next().is_some_and(first) && letters.all(rest) && name.encode_utf16().count() <= 255;
    if fits { Ok(()) } else { Err("A title begins with a letter and has letters, digits, spaces, ? and . in it.".into()) }
}

impl HostSession {
    /// Adds the range `to`, puts it in the place of the one titled `was`, or takes that one away. A protected sheet
    /// refuses. As protecting does, this leaves no step to undo.
    pub fn change_edit_range(&mut self, sheet: SheetId, was: Option<&str>, to: Option<EditRangeTo>) -> Result<(), String> {
        let host = &mut self.host;
        if host.model.sheet_by_id(sheet).is_none() {
            return Err("The worksheet is unavailable.".into());
        }
        if host.sheet_contents_protected(sheet) {
            return Err("Unprotect the sheet first.".into());
        }
        let mut ranges = host.edit_ranges(sheet);
        let at = match was {
            Some(was) => Some(ranges.iter().position(|range| same(&range.name, was)).ok_or("There is no such range.")?),
            None => None,
        };
        match to {
            None => drop(ranges.remove(at.ok_or("There is no such range.")?)),
            Some(to) => {
                check_name(&to.name)?;
                if ranges.iter().enumerate().any(|(index, range)| Some(index) != at && same(&range.name, &to.name)) {
                    return Err("Another range has this title.".into());
                }
                if to.areas.is_empty() || to.areas.iter().any(|area| area.sheet() != sheet) {
                    return Err("The range must be on this worksheet.".into());
                }
                let held = at.map(|at| ranges[at].clone()).unwrap_or_default();
                let password = match to.password {
                    RangePassword::Kept => held.password,
                    RangePassword::Set(password) => host.hash_password(password.as_deref()),
                };
                let range = EditRange { name: to.name, areas: to.areas, password, security: held.security };
                match at {
                    Some(at) => ranges[at] = range,
                    None => ranges.push(range),
                }
            }
        }
        let set_after = host.axis_edits.clone();
        host.edit_ranges.insert(sheet, HeldRanges { ranges, set_after });
        host.skin_view += 1;
        Ok(())
    }

    /// Opens the range `name` of `sheet` for changes, until the sheet is protected again or the workbook is closed.
    pub fn unlock_range(&mut self, sheet: SheetId, name: &str, password: &str) -> Result<(), ProtectionRefusal> {
        let range = self.host.edit_ranges(sheet).into_iter().find(|range| same(&range.name, name));
        let range = range.ok_or_else(|| ProtectionRefusal::Unknown("a range that is not there".into()))?;
        check_password(&range.password, Some(password))?;
        self.host.unlocked_ranges.insert((sheet, range.name.to_lowercase()));
        self.host.skin_view += 1;
        Ok(())
    }
}

impl HostState {
    /// The ranges of `sheet` that may be changed while it is protected, where they are now.
    pub fn edit_ranges(&self, sheet: SheetId) -> Vec<EditRange> {
        let file;
        let held = match self.edit_ranges.get(&sheet) {
            Some(held) => held,
            None => {
                let ranges = self.loaded().sheet(sheet).map(|loaded| loaded.edit_ranges().to_vec()).unwrap_or_default();
                file = HeldRanges { ranges, set_after: Vec::new() };
                &file
            }
        };
        let common = held.set_after.iter().zip(&self.axis_edits).take_while(|(then, now)| then == now).count();
        // Edits undone since then are taken back, and those made since then follow.
        let undone = held.set_after[common..].iter().rev().filter_map(|edit| {
            let back = match edit.change() {
                AxisChange::Insert => AxisChange::Delete,
                AxisChange::Delete => AxisChange::Insert,
            };
            AxisEdit::new(edit.sheet(), edit.axis(), back, edit.first(), edit.count()).ok()
        });
        let moves: Vec<_> = undone.chain(self.axis_edits[common..].iter().copied()).filter(|edit| edit.sheet() == sheet).collect();
        held.ranges.iter().filter_map(|range| {
            let mut range = range.clone();
            range.areas = range.areas.iter().filter_map(|&area| moves.iter().try_fold(area, |area, &edit| moved_area(edit, area))).collect();
            (!range.areas.is_empty()).then_some(range)
        }).collect()
    }

    /// Whether the cells of `range` may be changed now without its password.
    pub fn range_is_open(&self, sheet: SheetId, range: &EditRange) -> bool {
        range.password.is_empty() || self.unlocked_ranges.contains(&(sheet, range.name.to_lowercase()))
    }

    /// `areas` without the cells of open ranges.
    pub(crate) fn outside_open_ranges(&self, areas: &[GridArea]) -> Vec<GridArea> {
        let mut left = areas.to_vec();
        let mut read: Option<(SheetId, Vec<EditRange>)> = None;
        for sheet in areas.iter().map(|area| area.sheet()) {
            if read.as_ref().is_some_and(|(of, _)| *of == sheet) {
                continue;
            }
            let ranges = self.edit_ranges(sheet);
            for open in ranges.iter().filter(|range| self.range_is_open(sheet, range)).flat_map(|range| &range.areas) {
                left = left.into_iter().flat_map(|area| crate::copy_metadata::subtract(area, *open)).collect();
            }
            read = Some((sheet, ranges));
        }
        left
    }

    /// A copy of a sheet has its ranges too.
    pub(crate) fn copy_edit_ranges(&mut self, source: SheetId, copy: SheetId) {
        let ranges = self.edit_ranges(source);
        self.set_copied_ranges(ranges, copy);
    }

    /// The same for a sheet of the workbook `from`.
    pub(crate) fn take_edit_ranges(&mut self, from: &Self, source: SheetId, copy: SheetId) {
        self.set_copied_ranges(from.edit_ranges(source), copy);
    }

    fn set_copied_ranges(&mut self, mut ranges: Vec<EditRange>, copy: SheetId) {
        if ranges.is_empty() {
            return;
        }
        for area in ranges.iter_mut().flat_map(|range| &mut range.areas) {
            let on = |at: CellKey| CellKey::new(copy, at.row(), at.column()).expect("a cell of the grid");
            *area = GridArea::new(on(area.first()), on(area.last())).expect("an area of the grid");
        }
        self.edit_ranges.insert(copy, HeldRanges { ranges, set_after: self.axis_edits.clone() });
    }
}
