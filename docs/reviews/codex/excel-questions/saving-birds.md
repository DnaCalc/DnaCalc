# Does Excel use the old count after the name changes?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** In Manual without calculation before saving, Excel and DNA Calc keep the old values with `ca="1"` and `calcCompleted="0"`. In Automatic Excel finished before saving, even with 400,000 rows. That leaves no Excel example of saving partway through calculation. Excel calculated the results that DNA Calc omitted on opening the file.

Record the Windows Excel build, region and calculation settings. Use separate local copies. Before opening, inspect the saved files in the [DNA Calc case](../saving-birds.md). Confirm the name points at A2 and B1:B65 contain either 11, no cached values or 29. Record `calcPr` and any formula recalculation flags.

1. With Excel in Automatic and no other workbook open, open each file. Record B1 and B65 after opening and after Calculate Now and full calculation. Does the file with 11 differ from the one with no saved results? Keep the originals unchanged.
2. In Excel make a new workbook with A1 = 11, A2 = 29 and C1 = 7. Define `Birds` for the workbook as `=Sheet1!$A$1`. Fill B1:B65 with `=Birds`. Save, reopen and change only the name to `=Sheet1!$A$2`. Try saving before calculation finishes. If necessary increase the number of rows. Record whether Excel waits or accepts the save and whether any calculation was still in progress.
3. Compare with a completed save and one where C1 changed to 13 before the name edit. Inspect the name, saved results and flags in the copies. If every calculation finished first, leave the early-save question open.

[The earlier recording](../../../../crates/calc-doc/tests/fixtures/d1/excel-open.json#L21-L51) tests a wrong value and a missing value in a different worksheet.

## Does Excel recalculate the filtered subtotal on opening?

Try the [separate filter example](../saving-birds.md#a-filter-saves-40-for-the-visible-29) in Automatic. Confirm that only Wren is selected, row 2 is hidden and the saved totals are 40, absent or 29 before opening. In each copy record B1 and B65 on opening, after Calculate Now and after full calculation. Does Excel show 40 at any point? In a fresh Excel copy, try saving just after filtering. Record whether Excel waits and which totals and calculation flags it saves. Keep a completed save for comparison.
