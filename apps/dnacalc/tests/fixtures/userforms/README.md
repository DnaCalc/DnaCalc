# UserForm browser fixture (dc-3ir9d)

`controls.xlsm` is own work. Its form designer (UserForm1: Label1, TextBox1, CheckBox1, OptionButton1 and 2,
ListBox1, ComboBox1, CommandButton1 with Default, CommandButton2 with Cancel, Frame1 holding OptionButton3) was
made in the VBE of Excel 16.0 build 20625 by the Windows lane for frm1 (`frm1-form.xlsm`, 2026-12-10). The
module code was then replaced with `UserForm1.bas` and `ThisWorkbook.bas` through the calc-doc test support
`vba_project::replace_sources` (sources only; the designer storage is as Excel saved it).

Workbook_Open shows the form modally; OK writes the controls' values to A1:A6 and runs `Unload Me`; the macro
then writes B1. TextBox1_BeforeUpdate cancels while the box is empty (the focus stays), TextBox1_Exit writes B2 and
ListBox1_DblClick writes B3. `apps/dnacalc/tests/userform_browser.mjs` uses it in headless Chromium.
