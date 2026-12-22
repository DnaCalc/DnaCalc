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
