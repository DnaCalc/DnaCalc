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

## Answers, part 2

Asked by keys and mouse messages on new workbooks. `dialogs.json` holds the first run. The pictures are in the project's files:
excel-protection-dialogs-16.0.20625.zip. An underlined letter is marked with & here.

**Protect Sheet.** Title "Protect Sheet"; "&Password to unprotect sheet:" with the caret in it; "Protect worksheet and
&contents of locked cells", checked; "Allow all users of this worksheet to:" with this list, the first two checked: Select
&locked cells, Select &unlocked cells, &Format cells, For&mat columns, Format &rows, &Insert columns, I&nsert rows, Insert
&hyperlinks, &Delete columns, Delete ro&ws, &Sort, Use &AutoFilter, Use Pi&votTable and PivotChart, Edit o&bjects, &Edit
scenarios; OK (default) and Cancel. Check the letters in the pictures before relying on one. Tab goes password, contents,
the list as one stop (arrows, Home and End inside it), OK, Cancel, password.

- With "contents" off, OK is grey. With nothing allowed, OK protects: neither kind of cell can be selected.
- With a password: "Confirm Password", "&Reenter password to proceed.", "Sheet protection helps prevent accidental edits.", a link
  "Learn More", OK, Cancel. A different one: "Confirmation password is not identical." with OK. Protect Sheet then
  comes back with its password and checks still filled in.
- The checks belong to the sheet. Another sheet shows the first two checked; the same sheet, once unprotected, shows
  its own last choice.

**Protect Workbook.** Title "Protect Structure and Windows"; "&Password (optional):" with the caret; "Protect workbook for":
"&Structure", checked, and "Windows", grey and not checked; OK, Cancel. Tab goes password, Structure, OK, Cancel. With Structure
off, OK is grey. "Confirm Password" here says: "Caution: If you lose or forget the password, it cannot be recovered. It is
advisable to keep a list of passwords and their corresponding workbook and sheet names in a safe place.  (Remember that
passwords are case-sensitive.)". A different password gives the same message as above, and the first dialog comes back
with its password selected.

**Unprotect.** "Unprotect Sheet" and "Unprotect Workbook": "&Password:", OK, Cancel. A wrong password: "The password you supplied
is not correct. Verify that the CAPS LOCK key is off and be sure to use the correct capitalization." After OK no dialog
stays open and the protection is unchanged. Without a password the command unprotects at once.

**Menus and tabs**

| | Sheet tab's menu |
|---|---|
| Nothing protected | &Insert..., &Delete, &Rename, &Move or Copy..., &View Code, &Protect Sheet..., Tab Color, &Hide, &Unhide..., &Select All Sheets, &Link to this Sheet |
| Sheet protected | "Un&protect Sheet..." in place of "&Protect Sheet..." |
| Structure protected | grey: Insert, Delete, Rename, Move or Copy, Tab Color, Hide, Unhide |
| Two sheets grouped | "&Protect Sheet..." is grey, as is the ribbon's command; "U&ngroup Sheets" in place of the link |

With the structure protected, the + button is grey, and a double-click on a tab shows "Workbook is protected and cannot be
changed." with OK. A click still activates a sheet.

**Selecting on a protected sheet**, B2 and D4 unlocked:

| | Select locked cells off | Both Select items off |
|---|---|---|
| Click on a locked cell | nothing | nothing |
| Click on an unlocked cell | selects it | nothing |
| Arrow keys | go to the next unlocked cell | nothing |
| Tab | next unlocked cell | next unlocked cell |
| Enter | next unlocked cell | one row down, also to a locked cell |
| `Application.Goto` to a locked cell | error 1004 | error 1004, for an unlocked cell too |

Protecting with "Select locked cells" off moves the selection from a locked cell (A7) to the first unlocked one (B2). With both off it
stays on A7. The clicks were also checked with both items on, where they select any cell. Typing in a locked cell shows "The cell or chart you're trying to change is on
a protected sheet. To make a change, unprotect the sheet. You might be requested to enter a password." with OK.

**Not answered**

- The button texts in Review: the ribbon could not be read there. Excel's command labels stay "Protect Sheet..." and "Protect Workbook...".
- Dragging a tab: the messages did not move a tab on an unprotected book either.
- The Name Box; only `Application.Goto` was asked.
- The window after Ctrl+Y in part 3 was "Save your changes to this file?". With nothing to redo, Ctrl+Y may repeat a command;
  don't copy it from this.

## Commands on a protected sheet (dc-5m6h8, parts 1 and 6)

Excel 16.0.20625, 2026-12-23, `commands.tsv`. The ribbon's own commands (`CommandBars.ExecuteMso`), with the same steps on a sheet that is not protected.
"The message" is the one quoted above for typing in a locked cell.

**Nothing extra ticked**

| Command | Unlocked cell with a fill | Locked cell |
|---|---|---|
| Clear All | takes the value only; the fill, number format and Locked stay. Ctrl+Z brings the value back | grey |
| Clear Formats | grey | grey |
| Clear Contents | works, and Ctrl+Z | grey |
| Paste a bold, filled, locked cell | takes the value only; the format stays and the cell stays unlocked. Ctrl+Z works | the message |
| Paste Formatting | enabled, but does nothing and leaves nothing to undo | the message |

**A filter on A1:C6 made before protecting**

- Data > Clear, Reapply and Filter are grey, whether "Use AutoFilter" is ticked or not.
- Sort commands are grey without "Sort". With "Sort" ticked they are enabled: with all cells of the range unlocked the sort is done and
  Ctrl+Z takes it back; with all cells or a single one locked, the message. "Use AutoFilter" makes no difference.

**The filter arrow** (`filter-arrow.tsv`; Alt+Down on the header, then the menu's letters; the same on a range and on a table)

- With nothing ticked the arrow does nothing: no menu and no message.
- With "Use AutoFilter" ticked the menu opens with the same items enabled as on an unprotected sheet, the sorts too. Clear Filter works, and Ctrl+Z is offered.
- With "Use AutoFilter" but not "Sort", choosing a sort does nothing and says nothing.
- With both ticked the sort is taken when all cells are unlocked (read from Undo; the visible values were equal). With one locked cell in the range: the message.

## Format cells, links, notes, PivotTables and scenarios (dc-5m6h8, parts 2 to 5)

Excel 16.0.20625, 2026-12-23, `commands2.tsv`, asked the same way. Rows "by code" went through the object model, the others through the ribbon's command.

**"Format cells" ticked, an unlocked cell with a fill and the format 0.00**

- Clear All and Clear Formats also take the fill, the number format and **the cell's own unlocking: afterwards it is locked**. Ctrl+Z brings all of it back.
- Paste brings the source's fill, bold and number format, but the cell stays unlocked, though the source is locked. Paste Formatting the same.
- Not ticked: the table above holds; Clear Formats is grey and Paste brings the value only.
- A copied formula arrives as a formula, with its references moved, whether the box is ticked or not.

**"Insert hyperlinks"**

| | Unlocked cell | Locked cell |
|---|---|---|
| Ticked | Link, Clear Hyperlinks and Remove Hyperlink(s) are enabled | all grey |
| Not ticked | all grey | all grey |

Clear Hyperlinks takes the link and leaves the look. Remove Hyperlinks also takes the cell's format, so **the cell is locked afterwards**.

**"Edit objects"**: ticked, New Comment, Rectangle and Chart are enabled, and Delete takes away a note, on a locked cell too. Not ticked, all of them are
grey. Clear Comments shows as enabled in every case, but running it by its command name fails with an error, so what it does is not known.

**"Use PivotTable"**, a PivotTable made before protecting:

- Refresh is grey, ticked or not. Refresh All is enabled and stops with a message: ticked, "That command cannot be performed while a protected sheet contains
  another PivotTable report based on the same source data." and more; not ticked, "Cannot edit PivotTable on protected sheet."
- By code, ticked: a field can be moved to the columns or taken out; hiding an item, setting the page filter and RefreshTable are refused. Not ticked: all are refused.
  What a person's clicks in the PivotTable do is not asked yet.
- "Edit objects" makes no difference.

**"Edit scenarios"**, by code, two scenarios made before protecting, the changing cell unlocked: ticked, everything works. Not ticked, a scenario with "Prevent
changes" can be shown but not changed or deleted; one without it can be shown, changed and deleted; adding a scenario works. Scenario Manager is enabled in both cases.

**The apostrophe** (`apostrophe.tsv`, on a sheet that is not protected): `PrefixCharacter` of a range is `'` when all its cells have one, and Null when some do. A cell
typed as `'5` keeps the apostrophe when it gets the style Good or Normal, another number format or bold, and when it is copied. Clear Formats takes the
apostrophe away and leaves the text "5".

## The filter arrow's lists, right-click, Format Painter, keys and PivotTable arrows (dc-5m6h8, parts 1, 4, 6 and 7)

Excel 16.0.20625, 2026-12-23, region en-ZA (list separator comma, decimal point), English. By keys sent to Excel's own window: `commands3.tsv`. The sheet has A1:C6 with a filter, all cells locked.

**"Use AutoFilter" ticked: everything in the arrow's menu works as on an unprotected sheet.** Tried: typing in Search and Enter; clearing (Select All) and ticking one
value; Number Filters > Above Average; the dialogs of Number Filters > Equals and Text Filters > Begins With open; Filter by Color.

**Right-click > Filter > Filter by Selected Cell's Value**

- With "Use AutoFilter" ticked it filters, and **on a range without a filter it switches one on**. Data > Filter stays grey there.
- With nothing ticked nothing happens and nothing is said. Filter and Sort are not grey in the menu.
- Grey in the menu on a locked cell with nothing else ticked: Paste Special, Insert, Delete, Clear Contents, Quick Analysis, Get Data, Format Cells, Pick From Drop-down List, Define
  Name, Link. New Note is not in the menu. Left: Cut, Copy, Paste (its button is grey), Translate, New Comment, Link to this Range.

**Format Painter** from a bold, filled, locked cell on the same sheet

| "Format cells" | onto an unlocked cell | onto a locked cell |
|---|---|---|
| not ticked | nothing, no message | the "protected sheet" message |
| ticked | the format comes, and **the cell is locked afterwards** | the format comes |

This differs from Paste, which leaves the cell unlocked.

**Keys with "Select locked cells" off**, B2, D4, B6 and F2 unlocked, from B2

- Right, Tab, Up and Shift+Enter go by rows: B2, F2, D4, B6, B2. For Up and Shift+Enter that is the order by columns backwards.
- Down, Enter, Left and Shift+Tab: B2, B6, D4, F2, B2. Down and Enter go by columns; Left and Shift+Tab go by rows backwards.
- They wrap round without a stop. `Range.Select` still selects a locked cell from code, where `Application.Goto` fails.

**PivotTable arrows**

- "Use PivotTable" ticked: the row labels' arrow opens its list and a choice filters the table; the report filter's list opens. `ShowDetail` on a value (the double-click)
  makes the sheet with the rows.
- Not ticked: neither arrow does anything, without a message, and `ShowDetail` fails.

Not answered: dragging a selection over locked cells and dragging a tab (posted mouse moves drag nothing in Excel, also when nothing is protected), the Name Box, Scenario Manager's own
list with a hidden scenario, and part 8's button texts.

## Name Box, Scenario Manager, Review and the tab menu (2026-12-23, Excel 16.0.20625, en-ZA)

- The Name Box selects any cell, whatever the protection lets a person select. A new name typed there is not defined on a
  protected sheet.
- Scenario Manager without Edit scenarios: hidden scenarios are not listed, and Delete and Edit are grey for one with
  Prevent changes. Add, Merge, Summary, Show and Close stay on.
- Review: Protect Sheet becomes Unprotect Sheet; Protect Workbook keeps its text and is drawn pressed; Allow Edit Ranges
  and Spelling are grey while the sheet is protected.
- The sheet tab's menu: sheet protection changes only the text of Protect Sheet. Structure protection greys Insert,
  Delete, Rename, Move or Copy, Tab Color, Hide and Unhide.
- Not measured: dragging over locked cells and dragging tabs, which need real mouse input.
