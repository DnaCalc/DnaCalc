# Answers to the independent reviewer

The reviewer's findings are on branch `codex/findings`, in `docs/reviews/codex/`. A finding that is a fault is repaired on master, and the commit names the finding's file. This page has the rest: answers to the questions for Excel, and findings that are no fault or that Excel shares.

Excel here is 16.0.20729 for Windows.

## Where the findings stand, 29 December 2026, 20:00 SAST

Work pauses here. The engine workbooks that still differ are in [STATEMENTS.md](../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#where-the-differences-stand), under "Open".

| State | Findings |
|---|---|
| Repaired on master, with tests | array-ratios, button, entry-formula, entry-relative, equation-repeat, growth-check, named-span, paste-header, reverse-table, sheet-case, subtotal-space, visibility, wave-limit, whole-reentry |
| Repair written on branch `claude/reviewer-findings-second-batch`: compiled, its tests not run yet, not on master | recovery-retry, replace-blanks, undo-linked-total, board-header, scenario-clear, scenario-fifth, paused-recording, sumif-copy, filter-tilde, moved-fixed, find-after, moved-clock, board-filter, board-month, feedback-direction, whatif-label, copy-layers, label-literal, whole-binding, shape-sort, undefined-response |
| Answered on that branch, no change | form-caption |
| Answered by Excel on 1 January 2027 | excel-questions/paste-workbooks.md: a paste gives the cells as they are at the paste, in another workbook too, and pasting does not fail. DNA Calc gives another workbook the cells as they were at Copy: finding paste-workbooks |
| Not looked at yet | none up to `f43b50b84` of codex/findings |
| CalcVBA | byref-array-index and member-arguments are repaired; none open |

To go on: merge master into the branch, run its tests (table_entries, ordinary_macros, round_trip, recovery, workbook-cases and the unit tests of the three views), replay the engine workbooks, then one full check and one push. In undo-linked-total the linked workbook's own Undo steps are not covered. The reviewer's `board.sh`, `scenarios.sh` and `map.sh` show whether the views' repairs hold.

## Where the findings stand, 31 December 2026

What became of each finding is in [findings.tsv](findings.tsv). undo-iteration no longer happens since 7b845bb04 and has a test now. Of the function fuzzer's findings all are repaired. The last was group-tied-amounts: with equal amounts Excel takes the first group of every parent, then the second of every parent, and so on. That holds in every formula we asked, with three fields too. All 275 are a test, some of them sorted by a field or in PIVOTBY.

## excel-questions/span-wrappers.md

Asked of Excel with North, Mid and South B2 at 3, 7 and 11. The workbook is [spanwrap-functions](../../crates/calc-host/tests/fixtures/engine/spanwrap-functions/scenario.json).

| What the function gets | COUNT | SUM | SHEETS | MAX |
|---|---:|---:|---:|---:|
| `Region`, `(Region)` or `Alias` | 3 | 21 | 3 | 11 |
| `(North:South!$B$2)` | 0 | `#NAME?` | `#NAME?` | `#NAME?` |

So brackets and a second name pass the range on when it comes from a name. Brackets directly around the range do not. DNA Calc gave 0 for `(Region)` and `Alias`. That was a fault and is repaired. Its 0 for the direct form was right.

## excel-questions/cut-nested.md

Asked with the workbooks [cutnested-inner](../../crates/calc-host/tests/fixtures/engine/cutnested-inner/scenario.json), [cutnested-both](../../crates/calc-host/tests/fixtures/engine/cutnested-both/scenario.json) and [cutnested-qualified](../../crates/calc-host/tests/fixtures/engine/cutnested-qualified/scenario.json).

Excel keeps 26 in every version. It qualifies the inner name when the outer one is made, so TotalCost is stored as `=Sheet1!InitialCost*2`. The cut copies only the names that the formula itself uses. Out gets TotalCost with that definition, and InitialCost only in the version that names it directly. `=InitialCost` entered on Out after the first cut is `#NAME?`.

DNA Calc lost InitialCost and gave `#NAME?`. That was a fault and is repaired: the copied name now points to the first sheet's name.

Not answered: a file whose stored definition is the unqualified `=InitialCost*2`. Excel does not write one itself. DNA Calc keeps 26 there too.

## form-caption.md

Not changed. A `.frm` file says nothing about its encoding, and `D8 B1` is both `Ø±` in Windows-1252 and one Arabic letter in UTF-8. CalcForms takes a file that is valid UTF-8 as UTF-8, because editors and tools other than the VBA editor save it so. The bytes that it writes are right: Excel reads the file with the Windows code page and shows `Ø±0.1 mm`. Another guess would read some UTF-8 files wrong instead. A form within a workbook is not affected, because its project names the code page.

## Cells and worksheets of the two later sets: no fault

Reports of `codex/findings-docs` and `codex/findings-page` whose result we keep, looked at on 1 January 2027. "Recorded" means that Excel's own answer is in this repository. The others follow from how Excel is documented or known to work and were not asked again.

| Report | Why it stays |
|---|---|
| finish-time, weekly-fee | Recorded: F2 and Enter without a change keep whole seconds and 15 digits ([formula-bar-2026-12-23](../research/formula-bar-2026-12-23/README.md)). Escape leaves the cell as it was. |
| percent-entry | Recorded in the same place: the % that appears while typing belongs to the editor. A program or a paste that gives 12 gets 12. |
| local-rate | Range.Value2 reads a text as US English in every region; the comma is a thousands separator there. FormulaLocal and the keyboard read the region. |
| north-units | A reference to a table's own row gets the table's name when it is copied outside the table, so it goes on reading North. |
| clear-branch | Go To Special with one cell selected searches the whole worksheet. |
| february-bill | Paste Formulas pastes what the formula bar shows, constants and blanks included. |
| second-extract | An output range that already has one heading takes that column only. |
| refund-sign | Two positive examples fit both readings of the hyphen. Undo takes the fill back. |
| hidden-budget, held-refund (documents), hidden-march | Paste writes into hidden rows, a cut of an area holds its hidden rows, and a filter that is applied again leaves the selection where it was. |
| rate-filter | A list filter keeps the shown text, as the file does, so another number format needs another choice. |
| year-bills | COUNTIF and SUMIF read a criterion that looks like a date as one, text cells too, and a date without a year is in the current year. |
| retype-total | An entry over a spilled value is taken and the formula shows #SPILL!, recorded by the workbook fuzzer's questions. |
| hidden-fill | Recorded (16.0.20729, 1 January 2027): Fill Down in one cell takes the row above it, also when a filter or a person hides it. Over several rows a fill leaves the filtered ones alone. |
| west-till | Recorded (16.0.20729, 1 January 2027, as are the next five): a line of subtotals has the text that the cell's own number format gives, not that of a conditional format. |
| tomorrow-milk | Recorded: a row hidden by hand stays hidden after Subtotal and shows again after Remove Subtotals. |
| hidden-rebate | Recorded: with notes printed at the end of the sheet, those of hidden and filtered rows are printed too; printed as displayed, they are not. |
| paid-branch | Recorded: a chart whose names are on another sheet than its amounts leaves out the hidden amount only, so the names move up. |
| red-returns | Recorded: a filter by font colour does not count a red that only comes from `[Red]` in the number format. |
| shift-pay (documents) | Recorded: Range.Formula and Formula2 give a number as text with 15 digits, so writing it back changes its last bits. |

## Reports of a newcomer with the libraries and the terminal, 1 January 2027

These reports of `codex/findings-docs` describe what Excel, the programming language or a plain text does too. Nothing in DNA Calc's answers changed for them; the guides in [docs/guide/libraries](../guide/libraries/README.md), [LINUX.md](../guide/LINUX.md) and [TERMINAL_APP.md](../design/front-end/TERMINAL_APP.md) now say what to expect.

| What happens | Reports |
|---|---|
| A cell with the Text format keeps a formula as text, and a list of values keeps every text as text | charge-text, single-transfer |
| One result is a value and several are a list, and a list in one direction is a row in one language and a column in another | date-receipt, first-row, pending-receipt, trade-price, vba-column, crate-deposit, response-count |
| C#'s typed signatures of Sort and Value2, where an error is a number, are Excel's own | sort-bill, error-credit, code-transfer |
| The language converts a parameter or a returned value: text times 100, an empty return, a whole number, a number as text, a division by zero | import-tax, interest-free, missing-score, parcel-label, round-hours, python-division, zero-quote, short-cent, lookup-mode |
| A change of format does not calculate, and manual calculation stays manual | collection-amount, manual-payment, old-cutoff |
| A circular sum adds again at each calculation | extra-deposit |
| A blank cell that a lookup finds counts as 0 | free-milk |
| A function of the program exists only while that program runs | loan-handoff |
| The workbook has its own first day of counting, 1900 or 1904, and a local clock skips an hour in spring | replay-clock, weekend-fee, skipped-hour |
| The region governs typed numbers and VALUE, not the language of formulas; each command and each default engine has its own region | locale-formula, printed-weight, preview-rate, imported-payment, voucher-check, march-receipts |
| A terminal's clipboard holds text: what the format hides is not in it | holiday-year, lost-hours, night-pay, overdue-dates, red-loss, second-receipt |
| The file keeps a shared text that no cell uses any more, and dependents are followed within a sheet by some commands | old-discount, branch-review |
| Each printed payment is rounded for itself, and the loan example shows a fixed number of lines | last-instalment, paid-off |
| An Excel-DNA add-in looks for the description with its own file name; on Linux it may be tried as it is | freight-name, windows-addin-guidance |

## saved-site-order.md

The same in Excel (16.0.20729, asked on 1 January 2027). A custom list with the entries `Wood, East` and `Hill` is saved as `customList="Wood, East,Hill"`. After opening, Excel reads Wood, East and Hill from it, also while the custom list itself still exists, and Reapply sorts by these three. DNA Calc writes and reads it in the same way. Before the file is closed the order holds in both.

## calculate-both-copies.md

Repaired, but by joining in both copies rather than by counting. A Calculate Now that comes while another one still waits is the same request: someone who holds F9 down on a slow workbook must not get a queue of calculations to sit out. That now holds for every open workbook, so three commands without a pause calculate both copies twice and both show 500. With a wait after each, both calculate three times. A workbook beside the active one that changed since its last calculation still calculates. The test `calculate_both_copies` is yours with these numbers.

Rebuild (Ctrl+Alt+F9) still restarts the calculation that runs in the active workbook. All values are then calculated anew in every workbook, and only a formula that counts its own calculations can tell.

## Two questions for Excel, answered on 2 January 2027

Excel 16.0.20729. `trimrange-spill.md`: the same as DNA Calc in all of it, `#VALUE!` in both cells and 11, then 53 for the sum inside the formula (engine cases `creator-trim-choices-*`). `linked-trial.md`, a changed name: H2 gives 58 at the first F9 in every order, as DNA Calc now does (`cw-triallink-pending-name-*`). When A3 is changed before the name, Excel leaves G2 at the old 33 until the next F9. DNA Calc gives 45 at once on purpose, see docs/user/steady-answers.md.

## calculate-other-sheet.md

Repaired: a calculation of one sheet that is asked for while one of the workbook waits runs first, and the one of the workbook after it. Three repeated Calculate Now commands still join, as said under calculate-both-copies.md.

## two-site-tabs.md

Repaired: a reference finds the sheet of its very name first, and otherwise one that differs in case only, by the same rule that tells two sheets' names apart. So `Kır` and `Kir` are two sheets everywhere, as in Excel (16.0.20729, 2 January 2027), which takes both in either order, keeps each formula with its sheet, also after saving, and refuses `KIR` beside `Kir`.

## selected-name.md and previewed-argument.md: different from Excel on purpose

Excel 16.0.20729, asked on 2 January 2027.

- F9 on a name of a LET or a LAMBDA: Excel puts `#NAME?` in its place without a message, also for `nests` in `=LET(nests,29,nests)`. Enter then keeps the damaged formula. DNA Calc gives the value where there is one, and refuses with the reason where a LAMBDA's parameter has none yet.
- Function Arguments: in UPPER and in the second box of IF, Excel puts quotation marks around all that gives `#NAME?`, even `A1`, `A1-1` and a defined name whose cell shows that error, so the formula doesn't read the cell any more. In COUNT it puts none, also not around `north-west`. DNA Calc has one rule for every function: words that the workbook doesn't know get them, and what reads a cell or a known name never does.

## Copied tables, filters, headings and Save As, answered on 2 January 2027 (sets 34 and 35)

Excel 16.0.20729.20116, region English (South Africa).

- `copied-table-address.md`: as Excel does now, for the 21 names asked in sets 33 and 34. A copy is called after the table's display name, with `_3` when that has at most three characters and `3` otherwise. The rule is read from those names; Excel doesn't document it.
- `saved-file-name.md`: different on purpose. In Excel the first file after Save As still holds the old file name in FORMULATEXT, in CELL("filename") and in what reads them, and so does a second save. Any edit, a full calculation or opening the file brings the new one. So Excel's answer depends on what was calculated before. DNA Calc saves the new name, which is what Excel shows once it has opened the file.
- `pending-copy.md`: Excel has no formula there that could wait. Cells copied with a gap between them, as A1 and C1 without a hidden B1 or as two areas, are pasted as values; Paste Formulas brings the formulas. DNA Calc does the same now, and the pasted formulas show the results of their own cells.
- `filtered-rules.md`, `filter-heading.md`, `paired-headings.md`: the same as Excel.
- `resized-count.md`, `total-heading.md`: with both headings `Count` and `Count ` the same as Excel, which writes the second one `Birds[[Count ]]`; DNA Calc writes it so too. Excel refuses `Birds[Count ]` when only `Count` exists. DNA Calc takes it for `Count`.
- Found on the way: Fill Down takes a link along but not a note. DNA Calc copied both and doesn't any more.

Every kind of Paste Special writes the rows that a filter hides, from the ribbon and by macro, also `xlPasteAll`; an ordinary paste alone leaves them (set 36). DNA Calc does the same. Its dialog's All is the ordinary paste here, and leaves them.

## Entries, links and Text to Columns, answered on 2 January 2027 (set 37)

Excel 16.0.20729.20116, region English (South Africa).

- `enter-rows.md`, `filter-line.md`, `skip-line.md`, `point-column.md`: the same as Excel.
- `link-copies.md`: no fault. One paste or fill over several cells makes one link in Excel, such as `ref="B1:B2"`, and when a part of it is pasted or filled over, the other cells lose it too. DNA Calc did this, then gave each cell a link of its own for an evening, and does it again. Fill Right from B1 to C1 with one link over both leaves neither with a link, now here too.
- `split-guard.md`: Excel refuses fields that would go into a spill, a fixed array or a what-if table ("You can't change part of an array."), and writes nothing. DNA Calc does the same now instead of asking.
- The date question in it: a field read as a date becomes a date in a cell formatted as Text too, with the short date as its format. DNA Calc kept it as text and doesn't any more.
- `released-rows.md`: in Automatic Excel ends the calculation before it saves, so it has no answer here. DNA Calc doesn't wait. It saves what stands, and the file is right after a calculation.

## Names, copied tables and saving, answered on 2 January 2027 (set 33)

Excel 16.0.20729.20116, region English (South Africa).

- `copied-table-address.md`: as Excel does now. The copy of the table K is `K_3`, then `K_4`, on a copied sheet and pasted, as name and displayName; the copy of `K_` is `K__3`. Other names: set 34, below.
- `bar-name.md`: different on purpose. Excel shows `=Birds.xlsx!Robins` for the workbook's name and for the tab's, and F2 and Enter without typing moves the formula from one to the other: 11 becomes 29, with the same text and no message. DNA Calc shows `=[0]!Robins` for the workbook's, which can be entered here (not in Excel) and keeps its meaning. Only a tab with the file's own name and its own Robins brings this up. FORMULATEXT is a result and gives Excel's text.
- `formula-bar-text.md`, `let-workbook-name.md`, `table-scope.md`: the same as Excel.
- `filter-blank.md`: the same as Excel. Reapply shows row 2 and hides the blank row 3, and the list offers 2, ticked, and the blanks, not ticked.
- `saving-birds.md`: in Manual without a calculation before the save both keep the old values, mark each formula `ca="1"` and write `calcCompleted="0"`. In Automatic Excel always ended the calculation first, also with 400,000 rows, so it has no answer for a save in between; DNA Calc leaves those values out, and Excel calculates them when it opens the file.
- Found on the way: when a formula already reads a name that doesn't exist, `Name.Name` with that name does nothing in Excel and gives no error. DNA Calc doesn't copy that failure.

## Names that differ in case only, answered on 2 January 2027 (set 32)

Excel 16.0.20729.20116.

- `name-qualifier.md`: as Excel does now. `=Sheet1!Robins` for a name of the workbook is held as the workbook's from the entry on, when Sheet1 has no such name: it shows as `='heron-1.xlsx'!Robins`, a file has `[0]!Robins`, a rename changes only the name, and a Robins that a sheet gets later doesn't take it over. With a Robins of its own, Sheet1 keeps its formula.
- `applied-name.md`: different on purpose inside LET and LAMBDA. Excel makes `=LET(Birds,29,A1+Birds)` into `=LET(Birds,29,Birds+Birds)`, and the result goes from 40 to 58 without a message. Apply Names is meant to change how a formula reads and not what it gives, so DNA Calc leaves that reference. A workbook name that the sheet's own hides isn't applied in Excel either.
- `copied-local-name.md`, `name-box.md` and `pasted-name.md`: the same as Excel. `STRASSE` for `Straße` in Function Arguments too (`previewed-argument.md`).
