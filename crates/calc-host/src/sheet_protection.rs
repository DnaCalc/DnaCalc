//! The one answer to "may this edit change this sheet while it is protected" (dc-l74t0). The protection a sheet has
//! now is what a macro's `Protect` or `Unprotect` left this session, else what the file holds; `UserInterfaceOnly`
//! (held in the session, never saved) lets programs through. Every protection gate in calc-host and its object model
//! asks [`HostState::protection_refuses`].
use crate::{HostSession, HostState};
use calc_doc::{BookProtection, PasswordHash};
use calc_value::{GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};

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
    /// An edit the object model has already put through Excel's rule for it, with this function: a program's is let
    /// through here.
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
    /// AllowDeletingColumns.
    DeletingColumns = 6,
    /// AllowDeletingRows.
    DeletingRows = 7,
    /// AllowSorting.
    Sorting = 8,
    /// AllowFiltering.
    Filtering = 9,
}

/// A sheet's protection for contents as it is now.
#[derive(Clone, Copy, Debug)]
pub struct SheetProtection {
    /// `UserInterfaceOnly`: programs may edit; held for the session only.
    pub user_interface_only: bool,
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
#[derive(Clone, Debug)]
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

fn check_password(held: &PasswordHash, given: Option<&str>) -> Result<(), ProtectionRefusal> {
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
        self.host.skin_view += 1;
        self.discard_undo_history();
        Ok(())
    }

    /// Remove the protection of `sheet`, under its password when it has one.
    pub fn unprotect_sheet(&mut self, sheet: SheetId, password: Option<&str>) -> Result<(), ProtectionRefusal> {
        if let Some(held) = self.host.held_protection(sheet) {
            check_password(&held.password, password)?;
            self.host.sheet_protection_saves.insert(sheet, None);
            self.host.skin_view += 1;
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

    /// Whether a password guards the protection of `sheet`.
    pub fn sheet_password(&self, sheet: SheetId) -> bool {
        self.held_protection(sheet).is_some_and(|held| !held.password.is_empty())
    }

    /// The hash to keep of a new password. A salt is no secret, but it must differ from one file to the next: the
    /// system's random numbers where there are any, with the clock and a counter for the browser.
    fn hash_password(&self, password: Option<&str>) -> PasswordHash {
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
            allow: held.allow,
        })
    }

    /// Whether protection refuses `edit` of `sheet` by the current [`Editor`].
    pub fn protection_refuses(&self, sheet: SheetId, edit: ProtectedEdit<'_>) -> Result<bool, String> {
        self.protection_refuses_for(sheet, self.editor, edit)
    }

    /// Whether protection refuses `edit` of `sheet` by `editor`. A person is refused any edit of a protected sheet
    /// but a cell format the sheet allows (the views do not offer Excel's other allowed edits yet); a program under `UserInterfaceOnly` never is; any
    /// other program as Excel refuses it.
    pub fn protection_refuses_for(
        &self,
        sheet: SheetId,
        editor: Editor,
        edit: ProtectedEdit<'_>,
    ) -> Result<bool, String> {
        let Some(held) = self.sheet_protection(sheet) else {
            return Ok(false);
        };
        if editor == Editor::Person {
            // Excel 16.0.20625 (dc-28yxi, 2026-12-22): with AllowFormattingCells a person formats locked and
            // unlocked cells alike, and without it neither. Every other edit by a person is still refused here.
            return Ok(!matches!(edit, ProtectedEdit::Format) || !held.allows(Allow::FormattingCells));
        }
        if held.user_interface_only {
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
            ProtectedEdit::Checked => Ok(false),
            ProtectedEdit::Sheet => Ok(true),
        }
    }

    /// Whether a cell of `areas` is locked.
    fn any_locked(&self, areas: &[GridArea]) -> Result<bool, String> {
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
