//! The one answer to "may this edit change this sheet while it is protected" (dc-l74t0). The protection a sheet has
//! now is what a macro's `Protect` or `Unprotect` left this session, else what the file holds; `UserInterfaceOnly`
//! (held in the session, never saved) lets programs through. Every protection gate in calc-host and its object model
//! asks [`HostState::protection_refuses`].
use crate::HostState;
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

impl HostState {
    /// Who the current edit comes from: [`Editor::Program`] inside an object-model write.
    pub fn editor(&self) -> Editor {
        self.editor
    }

    /// The protection for contents `sheet` has now: what `Protect`/`Unprotect` left this session, else the file's
    /// `sheetProtection`; `None` when its contents are not protected.
    pub fn sheet_protection(&self, sheet: SheetId) -> Option<SheetProtection> {
        match self.sheet_protection_saves.get(&sheet) {
            Some(held) => held.as_ref().filter(|held| held.contents).map(|held| SheetProtection {
                user_interface_only: held.user_interface_only,
                allow: held.allow,
            }),
            None => {
                let loaded = self.loaded().sheet(sheet)?;
                loaded.protected().then(|| SheetProtection {
                    user_interface_only: false,
                    allow: loaded.protection().map_or([false; 11], |file| file.allow),
                })
            }
        }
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
