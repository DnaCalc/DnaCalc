# UserForm browser fixture (dc-3ir9d)

`controls.xlsm` is own work. Its form designer (UserForm1: Label1, TextBox1, CheckBox1, OptionButton1 and 2,
ListBox1, ComboBox1, CommandButton1 with Default, CommandButton2 with Cancel, Frame1 holding OptionButton3) was
made in the VBE of Excel 16.0 build 20625 by the Windows lane for frm1 (`frm1-form.xlsm`, 2026-12-10). The
module code was then replaced with `UserForm1.bas` and `ThisWorkbook.bas` through the calc-doc test support
`vba_project::replace_sources` (sources only; the designer storage is as Excel saved it).

Workbook_Open shows the form modally; OK writes the controls' values to A1:A6 and runs `Unload Me`; the macro
then writes B1. TextBox1_BeforeUpdate cancels while the box is empty (the focus stays), TextBox1_Exit writes B2 and
ListBox1_DblClick writes B3. `apps/dnacalc/tests/userform_browser.mjs` uses it in headless Chromium.

`all-controls.xlsm` is own work too: the frm1 Windows lane's `f5.xlsm` (Excel 16.0 build 20625, 2026-12-10), whose
form `Ev` holds one of every MSForms control (a Frame, a MultiPage with two pages, a TabStrip, a SpinButton, a
ScrollBar, an Image) as Excel's designer saved them. Tests replace its module code; the designer storage is Excel's.

`pages.xlsm` is `all-controls.xlsm` with `Pages.bas` as the form's code and `PagesWorkbook.bas` as ThisWorkbook's
(written through `vba_project::replace_sources`, which stores the package uncompressed): Workbook_Open shows the form;
turning MultiPage1's page, TabStrip1's tab and SpinButton1 write A1:A3, and CommandButton1 unloads it.

`messages.xlsm` is `all-controls.xlsm` with `Messages.bas` as the form's code and `PagesWorkbook.bas` as ThisWorkbook's:
the form asks with a MsgBox while it is created and again when CommandButton1 is pressed. Each must go away when it is
answered, while the form stays open.

`sheet-controls.xlsm` is own work and was never in Excel: `workbook_with_controls` (calc-host-vba `tests/opened_projects.rs`)
writes it. Its sheet `Controls` holds five ActiveX controls with the code of `SheetControls.bas`: RunButton (writes A1),
Words (A2), Pick (a drop-down list of F1:F3, linked to E1), Steps (a spin button, A3) and Ask (a MsgBox, A4).

`sheet-buttons.xlsm` is own work and was never in Excel: DNA Calc saved it from the workbook of calc-host-vba's macro fixture
with the code of `a_click_runs_the_macro_of_an_object` (calc-skin-host `tests/macro_pause.rs`). Forms controls: Go (a button
whose macro asks and writes A1:A2), Tick (a check box, A3), Pick (a combo box of G1:G3, linked to B1), Steps (a spinner, B2),
Slide (a scroll bar, B3) and Names (a list, B4); the rounded rectangle Badge has a macro too (A3).

`refedit.xlsm` is own work and was never in Excel: `workbook_with_refedit` (calc-host-vba `tests/opened_projects.rs`) writes it
from `all-controls.xlsm`, with `RefEdit.bas` as the form's code and `PagesWorkbook.bas` as ThisWorkbook's. The form holds one
RefEdit; its first value goes to A1, and what the person points at to A2. The form has a picture for the mouse, a black square of
16 by 16 with its point at 3, 4.

`sheet-presses.xlsm` is own work and was never in Excel: `package` (calc-skin-host `tests/macro_pause.rs`) wrote it from its
macro fixture. Worksheet_Change, Worksheet_SelectionChange and Workbook_SheetActivate add what they hear to F1.
