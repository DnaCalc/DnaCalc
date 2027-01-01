//! The one answer to "may this edit change this sheet while it is protected" (dc-l74t0). The protection a sheet has
//! now is what a macro's `Protect` or `Unprotect` left this session, else what the file holds; `UserInterfaceOnly`
//! (held in the session, never saved) lets programs through. Every protection gate in calc-host and its object model
//! asks [`HostState::protection_refuses`].
use crate::{HostSession, HostState};
use calc_doc::{BookProtection, PasswordHash};
use calc_value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};

/// Who is changing the workbook. `Worksheet.Protect UserInterfaceOnly:=True` protects against a person only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Editor {
    /// A person, through a view.
    #[default]
    Person,
    /// A program through the object model: a macro, a COM client or an add-in.
    Program,
}

/// What an edit changes, which decides what protection lets through.
#[derive(Clone, Copy, Debug)]
pub enum ProtectedEdit<'a> {
    /// Cell values and contents in these areas: a program may change unlocked cells.
    Cells(&'a [GridArea]),
    /// `Range.Sort` of this area: AllowSorting, and every cell unlocked (Excel, ww24/b case 1).
    Sort(GridArea),
    /// A cell format (font, fill, borders, number format, alignment, style, Locked): AllowFormattingCells, locked
    /// cells or not (ww24/b case 1: fmtLockedCell and fmtUnlockedCell are 1004 without it and both work with it;
    /// mac1-answers-2 step 37).
    Format,
    /// Row heights, hiding rows and fitting them: AllowFormattingRows, locked cells or not (mvf1 protection matrix).
    Rows,
    /// Column widths, hiding columns and fitting them: AllowFormattingColumns, locked cells or not.
    Columns,
    /// `Range.Insert` (`insert`) or `Range.Delete` of `area`. Cells shifted inside rows or columns: refused, unlocked or
    /// not. Whole rows or columns: AllowInsertingRows (Columns) for an insert; AllowDeletingRows (Columns) and every
    /// cell of them unlocked for a delete (mvf1 protection matrix, mvf1-protection.md).
    Shift {
        /// The rows, columns or cells inserted or deleted.
        area: GridArea,
        /// Insert, else Delete.
        insert: bool,
    },
    /// The choices of a filter that is there: AllowFiltering, for a person's drop-down arrows. It does not switch a
    /// filter on or off (Microsoft's documentation of `Worksheet.Protect`). The object model has rules of its own.
    Filter,
    /// The arrows of a PivotTable: AllowUsingPivotTables, for a person. A program may not hide items or choose a report
    /// filter's item, with it or without (docs/research/protection-2026-12-22).
    PivotFilter,
    /// The source rows of a PivotTable's value on a new sheet: AllowUsingPivotTables, for a program too.
    PivotDetail,
    /// Hyperlinks: AllowInsertingHyperlinks, for unlocked cells only (mvf1 protection matrix). The caller asks about the
    /// cells.
    Links,
    /// Shapes, charts and notes. A person may change them when Protect Sheet left "Edit objects" ticked; the object
    /// model asks its own rule for them first.
    Objects,
    /// An edit the object model has already put through Excel's rule for it, with this function: a program's is let
    /// through here. A person's has met no rule, so it is refused.
    Checked,
    /// Anything else the sheet holds (validation, rules, notes, dimensions, filters, merges, charts, links, page
    /// setup): only a program under `UserInterfaceOnly`.
    Sheet,
}

/// Index into [`SheetProtection::allow`]: the Allow* arguments of `Worksheet.Protect`, in order.
#[derive(Clone, Copy, Debug)]
pub enum Allow {
    /// AllowFormattingCells.
    FormattingCells = 0,
    /// AllowFormattingColumns.
    FormattingColumns = 1,
    /// AllowFormattingRows.
    FormattingRows = 2,
    /// AllowInsertingColumns.
    InsertingColumns = 3,
    /// AllowInsertingRows.
    InsertingRows = 4,
    /// AllowInsertingHyperlinks.
    InsertingHyperlinks = 5,
    /// AllowDeletingColumns.
    DeletingColumns = 6,
    /// AllowDeletingRows.
    DeletingRows = 7,
    /// AllowSorting.
    Sorting = 8,
    /// AllowFiltering.
    Filtering = 9,
    /// AllowUsingPivotTables.
    UsingPivotTables = 10,
}

/// A sheet's protection for contents as it is now.
#[derive(Clone, Copy, Debug)]
pub struct SheetProtection {
    /// `UserInterfaceOnly`: programs may edit; held for the session only.
    pub user_interface_only: bool,
    /// Whether drawing objects are protected too.
    pub objects: bool,
    /// The eleven Allow* flags, in `Worksheet.Protect` argument order.
    pub allow: [bool; 11],
}

impl SheetProtection {
    /// Whether the Allow* argument `flag` was given as True.
    pub fn allows(&self, flag: Allow) -> bool {
        self.allow[flag as usize]
    }
}

/// What [`HostSession::protect_sheet`] sets: the arguments of `Worksheet.Protect` and the Protect Sheet dialog.
#[derive(Clone, Default)]
pub struct ProtectSheet {
    /// The password, of which only a hash is kept. `None` or empty: no password.
    pub password: Option<String>,
    /// Locked cells.
    pub contents: bool,
    /// Drawing objects.
    pub objects: bool,
    /// Scenarios.
    pub scenarios: bool,
    /// Programs may edit; held for the session only.
    pub user_interface_only: bool,
    /// The eleven Allow* flags, in `Worksheet.Protect` argument order.
    pub allow: [bool; 11],
    /// Whether a person may not select locked cells, and unlocked cells.
    pub no_select: [bool; 2],
}

/// Why a sheet or the workbook could not be protected or unprotected. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtectionRefusal {
    /// It is protected with a password, and none was given.
    PasswordNeeded,
    /// The password given is not the one it is protected with.
    WrongPassword,
    /// The file holds a password whose hash is not modelled.
    Unknown(String),
    /// The workbook has no such sheet.
    NoSheet,
}

/// The protection of one sheet as the session holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldProtection {
    pub(crate) password: PasswordHash,
    pub(crate) contents: bool,
    pub(crate) objects: bool,
    pub(crate) scenarios: bool,
    pub(crate) allow: [bool; 11],
    pub(crate) no_select: [bool; 2],
    /// `UserInterfaceOnly`: held for the session (programs may edit), never saved (dc-l74t0).
    pub(crate) user_interface_only: bool,
}

impl HeldProtection {
    /// The protection that a copy of the sheet has: one that lets programs edit leaves the copy open, and only says that
    /// it did (Excel 16.0.20729, 28 December 2026, dc-3zb90).
    pub(crate) fn of_copy(self) -> Self {
        let kept = !self.user_interface_only;
        Self { contents: self.contents && kept, objects: self.objects && kept, scenarios: self.scenarios && kept, ..self }
    }

    pub(crate) fn to_save(&self) -> calc_doc::SheetProtectionSave {
        calc_doc::SheetProtectionSave {
            contents: self.contents,
            file: calc_doc::FileProtection {
                password: self.password.clone(),
                objects: self.objects,
                scenarios: self.scenarios,
                allow: self.allow,
                no_select: self.no_select,
            },
        }
    }
}

pub(crate) fn check_password(held: &PasswordHash, given: Option<&str>) -> Result<(), ProtectionRefusal> {
    if held.is_empty() {
        return Ok(());
    }
    let given = given.ok_or(ProtectionRefusal::PasswordNeeded)?;
    match held.matches(given) {
        Ok(true) => Ok(()),
        Ok(false) => Err(ProtectionRefusal::WrongPassword),
        Err(what) => Err(ProtectionRefusal::Unknown(what.to_owned())),
    }
}

impl HostSession {
    /// Protect `sheet`, as `Worksheet.Protect` and the Protect Sheet dialog do. A sheet protected with a password takes
    /// the new protection only under the same one (ww22 Protect.Again). Excel empties its Undo and Redo lists here
    /// (docs/research/protection-2026-12-22/undo.json).
    pub fn protect_sheet(&mut self, sheet: SheetId, protect: &ProtectSheet) -> Result<(), ProtectionRefusal> {
        if self.host.model().sheet_by_id(sheet).is_none() {
            return Err(ProtectionRefusal::NoSheet);
        }
        let held = self.host.held_protection(sheet).map(|held| held.password).filter(|held| !held.is_empty());
        let password = match held {
            Some(held) => {
                check_password(&held, Some(protect.password.as_deref().unwrap_or_default()))?;
                held
            }
            None => self.host.hash_password(protect.password.as_deref()),
        };
        let held = HeldProtection {
            password,
            contents: protect.contents,
            objects: protect.objects,
            scenarios: protect.scenarios,
            allow: protect.allow,
            no_select: protect.no_select,
            user_interface_only: protect.user_interface_only,
        };
        self.host.sheet_protection_saves.insert(sheet, Some(held));
        self.host.unlocked_ranges.retain(|(of, _)| *of != sheet);
        if let Some((_, while_protected)) = self.host.unselectable.get_mut().get_mut(&sheet) {
            *while_protected = false;
        }
        self.host.skin_view += 1;
        self.set_saved(false);
        self.discard_undo_history();
        Ok(())
    }

    /// `UserInterfaceOnly` for a sheet that is protected: programs may edit it from now on.
    pub(crate) fn open_to_programs(&mut self, sheet: SheetId) {
        if let Some(held) = self.host.held_protection(sheet) {
            self.host.sheet_protection_saves.insert(sheet, Some(HeldProtection { user_interface_only: true, ..held }));
            self.host.skin_view += 1;
        }
    }

    /// Remove the protection of `sheet`, under its password when it has one.
    pub fn unprotect_sheet(&mut self, sheet: SheetId, password: Option<&str>) -> Result<(), ProtectionRefusal> {
        if let Some(held) = self.host.held_protection(sheet) {
            check_password(&held.password, password)?;
            self.host.sheet_protection_saves.insert(sheet, None);
            self.host.skin_view += 1;
            self.set_saved(false);
        }
        Ok(())
    }

    /// `Workbook.Protect` (docs/research/protection-2026-12-22/structure.tsv). `structure` set protects, and leaves a
    /// protection that is there, with its password or without one. `structure` omitted switches, and `false` removes.
    /// Undo and Redo stay. Excel protects no windows any more, and saves nothing for them.
    pub fn protect_workbook(&mut self, password: Option<&str>, structure: Option<bool>) -> Result<(), ProtectionRefusal> {
        match (self.host.structure_protected(), structure) {
            (true, Some(true)) | (false, Some(false)) => Ok(()),
            (true, _) => match self.unprotect_workbook(Some(password.unwrap_or_default())) {
                // Excel was asked with the right password only.
                Err(ProtectionRefusal::WrongPassword) => Err(ProtectionRefusal::Unknown(
                    "Workbook.Protect that unprotects the structure without its password".to_owned(),
                )),
                other => other,
            },
            (false, _) => {
                let password = self.host.hash_password(password);
                self.host.book_protection = Some(Some(BookProtection { structure: true, windows: false, password }));
                self.host.skin_view += 1;
                self.set_saved(false);
                Ok(())
            }
        }
    }

    /// Remove the protection of the workbook's structure, under its password when it has one.
    pub fn unprotect_workbook(&mut self, password: Option<&str>) -> Result<(), ProtectionRefusal> {
        if let Some(held) = self.host.book_protection() {
            check_password(&held.password, password)?;
            self.host.book_protection = Some(None);
            self.host.skin_view += 1;
            self.set_saved(false);
        }
        Ok(())
    }
}

impl HostState {
    /// The protection of the workbook's structure and windows as it is now, else the file's.
    pub fn book_protection(&self) -> Option<BookProtection> {
        match &self.book_protection {
            Some(held) => held.clone(),
            None => self.loaded().book_protection(),
        }
    }

    /// Refuses a password that would not unprotect the workbook. The protection stays.
    pub fn check_workbook_password(&self, password: Option<&str>) -> Result<(), ProtectionRefusal> {
        self.book_protection().map_or(Ok(()), |held| check_password(&held.password, password))
    }

    /// Whether sheets cannot be added, removed, moved, renamed, hidden or shown.
    pub fn structure_protected(&self) -> bool {
        self.book_protection().is_some_and(|held| held.structure)
    }

    /// The whole protection of `sheet`: what `Protect` or `Unprotect` left this session, else the file's. A copy of the
    /// sheet takes it too.
    pub(crate) fn held_protection(&self, sheet: SheetId) -> Option<HeldProtection> {
        if let Some(held) = self.sheet_protection_saves.get(&sheet) {
            return held.clone();
        }
        let loaded = self.loaded().sheet(sheet)?;
        let file = loaded.protection().cloned().unwrap_or_default();
        (loaded.protected() || file.objects || file.scenarios).then(|| HeldProtection {
            contents: loaded.protected(),
            password: file.password,
            objects: file.objects,
            scenarios: file.scenarios,
            allow: file.allow,
            no_select: file.no_select,
            user_interface_only: false,
        })
    }

    pub(crate) fn edited_by_a_program(&self) -> bool {
        self.editor == Editor::Program
    }

    /// Whether a person may not change the shapes, pictures and charts of `sheet`. What a macro may do depends on the
    /// member (`automation/protection.rs`, `guard_objects`).
    pub(crate) fn objects_are_protected(&self, sheet: SheetId) -> bool {
        self.editor == Editor::Person && self.held_protection(sheet).is_some_and(|held| held.objects)
    }

    /// What people may select and change on the protected `sheet`: whether objects and scenarios are protected, the
    /// eleven Allow* flags, and whether locked and unlocked cells may not be selected. `None` when its contents are not
    /// protected.
    pub fn sheet_limits(&self, sheet: SheetId) -> Option<ProtectSheet> {
        self.held_protection(sheet).filter(|held| held.contents).map(|held| ProtectSheet {
            password: None,
            contents: true,
            objects: held.objects,
            scenarios: held.scenarios,
            user_interface_only: held.user_interface_only,
            allow: held.allow,
            no_select: {
                let set = self.unselectable.borrow().get(&sheet).copied().unwrap_or_default().0;
                [held.no_select[0] || set[0], held.no_select[1] || set[1]]
            },
        })
    }

    /// `Worksheet.EnableSelection`: 0 lets all cells be selected, xlUnlockedCells (1) only the unlocked ones and
    /// xlNoSelection (-4142) none.
    pub(crate) fn enable_selection(&self, sheet: SheetId, which: i32) {
        let protected = self.sheet_limits(sheet).is_some();
        self.unselectable.borrow_mut().insert(sheet, ([which != 0, which == -4142], protected));
    }

    /// Whether a password guards the protection of `sheet`.
    pub fn sheet_password(&self, sheet: SheetId) -> bool {
        self.held_protection(sheet).is_some_and(|held| !held.password.is_empty())
    }

    /// The hash to keep of a new password. A salt is no secret, but it must differ from one file to the next: the
    /// system's random numbers where there are any, with the clock and a counter for the browser.
    pub(crate) fn hash_password(&self, password: Option<&str>) -> PasswordHash {
        use std::hash::{BuildHasher, RandomState};
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(password) = password.filter(|password| !password.is_empty()) else {
            return PasswordHash::default();
        };
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let clock = self.clock.unwrap_or_default().to_bits();
        let half = || RandomState::new().hash_one((count, clock, self.command_scope, self.revision().get())).to_le_bytes();
        let mut salt = [0; 16];
        salt[..8].copy_from_slice(&half());
        salt[8..].copy_from_slice(&(u64::from_le_bytes(half()) ^ clock ^ count).to_le_bytes());
        PasswordHash::new(password, salt)
    }

    /// Who the current edit comes from: [`Editor::Program`] inside an object-model write.
    pub fn editor(&self) -> Editor {
        self.editor
    }

    /// The protection for contents `sheet` has now: what `Protect`/`Unprotect` left this session, else the file's
    /// `sheetProtection`; `None` when its contents are not protected.
    pub fn sheet_protection(&self, sheet: SheetId) -> Option<SheetProtection> {
        self.held_protection(sheet).filter(|held| held.contents).map(|held| SheetProtection {
            user_interface_only: held.user_interface_only,
            objects: held.objects,
            allow: held.allow,
        })
    }

    /// Whether protection refuses `edit` of `sheet` by the current [`Editor`].
    pub fn protection_refuses(&self, sheet: SheetId, edit: ProtectedEdit<'_>) -> Result<bool, String> {
        self.protection_refuses_for(sheet, self.editor, edit)
    }

    /// Whether protection refuses `edit` of `sheet` by `editor`. A program under `UserInterfaceOnly` is refused nothing.
    /// Otherwise a person and a program meet the same rules: Excel's dialog offers a person what the Allow* arguments
    /// name, and was seen to format locked and unlocked cells alike for a person (dc-28yxi).
    pub fn protection_refuses_for(
        &self,
        sheet: SheetId,
        editor: Editor,
        edit: ProtectedEdit<'_>,
    ) -> Result<bool, String> {
        if matches!(edit, ProtectedEdit::Objects) {
            // Also where the cells are open, and for a macro under `UserInterfaceOnly` (mvf1: AddComment).
            return Ok(self.held_protection(sheet).is_some_and(|held| held.objects));
        }
        let Some(held) = self.sheet_protection(sheet) else {
            return Ok(false);
        };
        if editor == Editor::Program && held.user_interface_only {
            return Ok(false);
        }
        match edit {
            ProtectedEdit::Cells(areas) => self.any_locked(areas),
            ProtectedEdit::Sort(area) => Ok(!held.allows(Allow::Sorting) || self.any_locked(&[area])?),
            ProtectedEdit::Format => Ok(!held.allows(Allow::FormattingCells)),
            ProtectedEdit::Rows => Ok(!held.allows(Allow::FormattingRows)),
            ProtectedEdit::Columns => Ok(!held.allows(Allow::FormattingColumns)),
            ProtectedEdit::Shift { area, insert } => {
                let whole_rows = area.first().column() == 1 && area.last().column() == MAX_COLUMNS;
                let whole_columns = area.first().row() == 1 && area.last().row() == MAX_ROWS;
                let flag = match (whole_rows, whole_columns, insert) {
                    (true, _, true) => Allow::InsertingRows,
                    (true, _, false) => Allow::DeletingRows,
                    (false, true, true) => Allow::InsertingColumns,
                    (false, true, false) => Allow::DeletingColumns,
                    (false, false, _) => return Ok(true),
                };
                Ok(!held.allows(flag) || (!insert && self.any_locked(&[area])?))
            }
            ProtectedEdit::Filter => Ok(editor == Editor::Person && !held.allows(Allow::Filtering)),
            ProtectedEdit::PivotFilter => Ok(editor == Editor::Program || !held.allows(Allow::UsingPivotTables)),
            ProtectedEdit::PivotDetail => Ok(!held.allows(Allow::UsingPivotTables)),
            ProtectedEdit::Links => Ok(!held.allows(Allow::InsertingHyperlinks)),
            ProtectedEdit::Objects => Ok(held.objects),
            ProtectedEdit::Checked => Ok(editor == Editor::Person),
            ProtectedEdit::Sheet => Ok(true),
        }
    }

    /// Whether protection keeps `at` from being changed: it is locked, and in no range that is open for changes.
    pub fn cell_is_locked(&self, at: CellKey) -> bool {
        crate::automation::style_locked(self, self.cell_style(at)) && !self.outside_open_ranges(&[GridArea::cell(at)]).is_empty()
    }

    /// Whether a person may not select `areas` of `sheet`: it is protected without Select locked cells and one of them
    /// is locked, or without either Select item.
    pub fn selecting_refused(&self, sheet: SheetId, areas: &[GridArea]) -> bool {
        self.sheet_limits(sheet).is_some_and(|limits| self.keeps_from(limits.no_select, areas))
    }

    /// Whether `Application.Goto` is refused `areas`. Excel refuses it where EnableSelection was set on a sheet that was
    /// protected already (`goto-locked` of bundle 3), and not where Protect came after it (`real-macros-3`).
    pub(crate) fn going_refused(&self, sheet: SheetId, areas: &[GridArea]) -> bool {
        let before = self.unselectable.borrow().get(&sheet).is_some_and(|(_, while_protected)| !while_protected);
        match self.held_protection(sheet).filter(|_| before) {
            Some(held) => held.contents && self.keeps_from(held.no_select, areas),
            None => self.selecting_refused(sheet, areas),
        }
    }

    fn keeps_from(&self, no_select: [bool; 2], areas: &[GridArea]) -> bool {
        match no_select {
            [_, true] => true,
            [true, false] => self.any_style_locked(areas).unwrap_or(true),
            _ => false,
        }
    }

    /// The unlocked cell after `from`, or before it: along the rows, or down the columns with `by_column`. `None` when
    /// there is none that way. Hidden cells and the covered cells of a merge are passed over.
    pub fn next_unlocked(&self, from: CellKey, by_column: bool, forward: bool) -> Option<CellKey> {
        self.unlocked_from(from.sheet(), Some(from), by_column, forward)
    }

    /// The first unlocked cell of `sheet`, or the last one.
    pub fn first_unlocked(&self, sheet: SheetId, by_column: bool, forward: bool) -> Option<CellKey> {
        self.unlocked_from(sheet, None, by_column, forward)
    }

    fn unlocked_from(&self, sheet: SheetId, from: Option<CellKey>, by_column: bool, forward: bool) -> Option<CellKey> {
        // Lines are rows read left to right, or columns read down. A position is (line, place in it).
        let turned = |row: u32, column: u32| if by_column { (column, row) } else { (row, column) };
        let whole = GridArea::new(CellKey::new(sheet, 1, 1).ok()?, CellKey::new(sheet, MAX_ROWS, MAX_COLUMNS).ok()?).ok()?;
        let unlocked: Vec<_> = crate::format::format_regions(self, whole).ok()?.into_iter()
            .filter(|run| !crate::automation::style_locked(self, run.format))
            .map(|run| (
                turned(run.area.first().row(), run.area.first().column()),
                turned(run.area.last().row(), run.area.last().column()),
            ))
            .collect();
        let merges = self.merged_areas(sheet);
        let hidden = |axis, index| self.model().definitions().axis_layouts().get(sheet, axis, index).hidden();
        let mut at = from.map(|from| turned(from.row(), from.column()));
        loop {
            let next = unlocked.iter().filter_map(|&(first, last)| {
                let Some((line, place)) = at else { return Some(if forward { first } else { last }) };
                if forward {
                    if (first.0..=last.0).contains(&line) && place < last.1 {
                        return Some((line, first.1.max(place + 1)));
                    }
                    let line = first.0.max(line + 1);
                    (line <= last.0).then_some((line, first.1))
                } else {
                    if (first.0..=last.0).contains(&line) && place > first.1 {
                        return Some((line, last.1.min(place - 1)));
                    }
                    let line = last.0.min(line - 1);
                    (line >= first.0).then_some((line, last.1))
                }
            });
            let found = if forward { next.min() } else { next.max() }?;
            let (row, column) = turned(found.0, found.1);
            let cell = CellKey::new(sheet, row, column).ok()?;
            let covered = merges.iter().any(|merge| merge.contains(cell) && merge.first() != cell);
            let line = if by_column { calc_doc_model::Axis::Columns } else { calc_doc_model::Axis::Rows };
            let place = if by_column { calc_doc_model::Axis::Rows } else { calc_doc_model::Axis::Columns };
            if hidden(line, found.0) {
                // Leave the hidden line at once: it can hold a million cells.
                at = Some((found.0, if forward { u32::MAX } else { 0 }));
            } else if covered || hidden(place, found.1) {
                at = Some(found);
            } else {
                return Some(cell);
            }
        }
    }

    /// Whether a cell of `areas` is locked and in no range that is open for changes.
    pub(crate) fn any_locked(&self, areas: &[GridArea]) -> Result<bool, String> {
        self.any_style_locked(&self.outside_open_ranges(areas))
    }

    fn any_style_locked(&self, areas: &[GridArea]) -> Result<bool, String> {
        if areas.is_empty() {
            return Ok(false);
        }
        Ok(crate::format::format_samples(self, areas)?
            .into_iter()
            .any(|at| crate::automation::style_locked(self, self.cell_style(at))))
    }

    /// Whether protection refuses a sheet-wide edit of `sheet` by the current editor ([`ProtectedEdit::Sheet`]).
    pub fn sheet_edit_refused(&self, sheet: SheetId) -> bool {
        self.protection_refuses(sheet, ProtectedEdit::Sheet).unwrap_or(true)
    }
}
