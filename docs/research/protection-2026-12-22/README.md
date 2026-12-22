# Protecting sheets and the workbook's structure

Questions for Excel on Windows (dc-7z17s, dc-9b7zd). `docs/plan/windows-evidence/{ww22,ww24,mvf1}` already answer
Worksheet.Protect, its Allow* arguments, its passwords and what a protected sheet refuses.

## 1. Through the object model

`job.ps1`, a job for `tools/excel-session`. No VBA.

## 2. By hand or with UI Automation

A dialog's texts are wanted as they are shown: title, labels with their underlined letters, buttons, tab order, which
control has the focus, and what is checked at first. A picture of each is enough. Use a new workbook of three sheets.

1. Review > Protect Sheet, Review > Protect Workbook, then for each with a password the Confirm Password dialog, and for
   each the message when the second password differs. Also OK with nothing at all allowed, and OK with "Protect worksheet
   and contents of locked cells" off.
2. Unprotect Sheet and Unprotect Workbook of a protected one with a password: the dialog, and the message for a wrong
   password. Does the dialog stay open after it?
3. The button texts in Review and on the sheet tab's menu while protected and not protected.
4. With the structure protected: which items of the sheet tab's menu are grey, what the + button, a double-click on a tab
   (rename) and dragging a tab do.
5. Protect one sheet, then open Protect Sheet on another sheet: are the checks of the first time remembered?
6. With "Select locked cells" off: a click on a locked cell, arrow keys, Tab, Enter, and typing an address of a locked cell
   in the Name Box. With both Select items off: the same.
7. With two sheets grouped: is Protect Sheet grey?

## 3. The undo list

Each on a new workbook after typing 1 in A1 and 2 in A2 by keyboard. Read the Undo drop-down before and after, then press
Ctrl+Z twice and say what happened. (Reading `Application.CommandBars("Standard").Controls("&Undo")` is enough for the
list.)

1. Protect Sheet, without a password.
2. Protect Sheet and Unprotect Sheet.
3. Protect Workbook (structure), and then Unprotect.
4. Protect Sheet cancelled; Unprotect Sheet with a wrong password.
5. Redo: type 1, type 2, Ctrl+Z, Protect Sheet, then Ctrl+Y.
6. Does Protect Sheet show any warning that it cannot be undone?

## Answers, parts 1 and 3

Excel 16.0.20625, 2026-12-22, new workbooks and made-up passwords.

**Object model** (`structure.tsv`, `selection.tsv`, `saved.tsv`)

- `Protect` without a Structure argument switches: called on a book whose structure is protected it unprotects it, also
  over a password (`Protect "abc"` twice). With Structure True it stays protected.
- Protecting again over a password needs no password. `Protect "xyz", True` over `abc` is accepted, and `Protect "abc",
  False` then unprotects the structure. Not asked: whether `xyz` had replaced `abc`, and Structure False without the
  right password.
- `Protect "xyz", True` over a protection without a password is accepted but sets none: any `Unprotect` then works.
- Windows does nothing: ProtectWindows stays False and nothing is saved for it.
- A wrong password is error 1004 with the text in `structure.tsv`; case counts. A number is taken as its text (123).
- `Unprotect` of a book without a password accepts any password, also when nothing is protected.
- A protected structure refuses adding, copying, moving, deleting, hiding and naming a sheet (its own name too) and
  Tab.Color. It allows cell values, names, sheet protection, and copying a sheet to a new book, which is not protected.
- Saved: `lockStructure="1"`, with SHA-512 and 100,000 rounds for a password. An empty password saves none.
- `EnableSelection` does not stop `Range.Select` from code. It is saved as `selectLockedCells` (1) or with
  `selectUnlockedCells` (-4142), and read again on opening.

**Undo list** (`undo.json`; keys sent to the grid, the dialogs opened by their ribbon commands)

| Step after typing 1 and 2 | Undo and Redo lists |
|---|---|
| Nothing (control) | `Typing '2' in A2`, `Typing '1' in A1`; Ctrl+Z twice empties both cells |
| Protect Sheet | both empty; Ctrl+Z does nothing |
| Protect Sheet, Unprotect Sheet | stay empty |
| Protect Workbook, and then Unprotect | unchanged; Ctrl+Z still undoes the typing, also while protected |
| Protect Sheet cancelled | unchanged |
| Unprotect Sheet, wrong password | empty since Protect Sheet |
| 1, 2, Ctrl+Z, Protect Sheet, Ctrl+Y | the redo is gone; the cell stays empty and a window came up (text not recorded) |

Neither command warns that it cannot be undone, and neither puts an item of its own in the list.
