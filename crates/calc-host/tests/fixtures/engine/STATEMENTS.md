# Excel calculation statements and executable cases

## Summary

The suite contains **1958 source-linked workbooks**. See [further experiments](#further-experiments) for the latest findings.

**Most differences found below are repaired.** The sections keep what each round found, with the DNA Calc
build it ran on. [Where the differences stand](#where-the-differences-stand) says what is repaired and what is open.

The [48 cases on names and conditional counts](#names-and-conditional-counts)
expose two differences. Excel includes a named subtotal in an outer total
where DNA Calc excludes it. In a conditional count that covers its own cell,
Excel responds to edits when the first criterion excludes that cell.

The [64 cases from
ten more spreadsheet implementations](#other-spreadsheet-implementations)
exposed a calculation difference even when the formula's own row is never
selected. In [the shortest comparison](other-ep-excluded-sumif/scenario.json),
Excel updates a total from 6 to 9. DNA Calc keeps 6 through a full rebuild.

The [86 tracker, Gist and creator workbooks](#deep-behaviour-tests) exposed 35 formula mismatches in
six cases. The most useful numerical example is [a three-term running sum](gist-scan-plus/scenario.json).
In SCAN and REDUCE, Excel returned zero where DNA Calc returned 0.125.
Both engines returned zero for the same additions in separate worksheet cells.
Three of the six cases show disagreements about overlapping spills and their readers.

Both differences from the [original 64 workbooks](#williams-and-microsoft) have been fixed.
The [15 follow-up cases](#questions-that-followed) run with the full engine corpus, outside the source groups.
[Run all 1958 or select a group](#run-from-the-repository-root).

## Where the differences stand

This snapshot covers all 1160 workbooks on 29 December 2026. Only the cases under "Open", two `fuzz-*` cases, three cases of an older fault of Excel's own COUNTBLANK (`countblank-blocks`, `whole-column`, `outside-countblank`) and the formula texts of `async-xll` and `rtd` differ. The figures under [further experiments](#further-experiments) are those of the day each batch was made, before the repairs.
`summary.json` holds the counts.

| Repaired | Rule in Excel | Workbooks |
|---|---|---|
| Conditional functions over their own cell | The target is read only in the rows the criteria select, and a criteria range only in the rows the criteria before it leave open. A formula in a row that is left out is on no circular reference. | `other-ep-excluded-*`, `other-ep-conditional-*`, `other-ep-multi-*`, `other-ep-count-self-*`, `other-ep-criterion-self-*`, `other-ep-exclude-*` |
| Nested subtotals | SUBTOTAL and AGGREGATE leave out a cell whose own text calls one of them, in a LAMBDA or an untaken branch too, and the cells it spills into. They count a cell that gets its subtotal from a defined name. | `creator-subtotal-*`, `creator-nest-*`, `creator-aggregate-name` |
| Sums near zero in SCAN and REDUCE | The last addition or subtraction of a LAMBDA's body is adjusted near zero, as a formula's is. LET's result is not. | `gist-scan-*`, `gist-cancel-*` |
| Names for a range across sheets | As an argument the name is what the range itself is, `=SUM(RegionData)` as `=SUM(North:South!B2)`. | `creator-span-*` |
| Two table columns with one heading | The column on the right gets the number, also when the heading was typed over the left one. | `creator-header-*` |
| Which cells hold a formula | Every cell of an old array formula and every cell that a what-if table fills does: ISFORMULA is TRUE and FORMULATEXT gives the text in braces. Of a spill only the first cell does. | `creator-detect-*`, `creator-cse-whole`, `creator-cse-row-order` |
| What-if tables whose trial values read the input cell | A row or column value is worked out while the values of the table cell before stand: down the rows for a column input, across the columns for a row input, row by row for both. | `creator-substitute-*`, `creator-trial-trial-formula` |
| What-if tables beside others, and Range.Calculate | While one table sets its input cells, the cells of another keep their values. Range.Calculate leaves the cells of a table as they are. | `creator-trial-*` |
| Two spills that cross in an opened file | The second is not on a circular reference with the first. | `gc-unblock-shrink` |
| Formula text of EDATE and EOMONTH | A range given to a function that refuses ranges is shown without `@`. | `creator-lift-edate`, `creator-lift-eomonth` |
| Steps that calculate though they change nothing | A name given the definition it had, automatic mode set again, a sort of more than one row that moves none, rows hidden that are hidden, and a filter applied again. A table resized to the area it has does not. | `cw-action-*`, `cw-settings-*`, `ms-pass-sort`, `ms-sortpass-*`, `cw-rowpass-*`, `ms-columncalc-resize` |
| A table that grows over filled cells | They keep what they hold, a formula or an error too. Only blank cells take the column's formula. | `ms-expand-*`, `ms-columncalc-grow`, `ms-columncalc-hole` |
| A column formula under a filter | It goes into the rows that show. | `ms-columncalc-filter` |
| Hidden rows and filters | Applying a filter shows the rows hidden by hand that meet it. A text key ignores the spaces around a cell's text, and a blank key also finds empty text. | `creator-filterkey-*`, `creator-vismask-*`, `creator-visibility-mixed`, `cw-rowcalc-*` |
| `@` in shown formulas | A formula entered through Range.Formula shows every `@` that Formula2 has. | `ms-dialect-*` |
| A formula whose result covers cells it reads | `=A1:C5` in B3 is a numeric 0 and does not spill. One entered beside its source finishes once and then stands on a circle. A file's values of such a spill stay as they are. | `gc-self-overlap`, `gc-footprint-*`, `gc-fringe-*`, `spill-own-source*`, `circle-spill-readers` |
| Readers of a spill that reads its own cells | Once the block is cleared the spill shows, and a formula that reads its first cell keeps `#SPILL!`. | `gc-fill-crossing`, `spill-own-source-readers` |
| Readers of `B2#` when a row of the spill is hidden | They keep their value until the anchor's own row is hidden or shown, or something calculates them. | `creator-spillhide-*`, `creator-hiddenagg-spill` |
| Several rows shown at once under a filter | When one of them shows already, the rows the filter hides stay hidden and a SUBTOTAL stays as it was. When all of them are hidden, they are shown. See the [mixed selection tests](#showing-a-mix-of-visible-and-filtered-rows). | `cw-rowcalc-unhide`, `show-rows-filter`, `cw-showmix-*` |
| Range.Calculate on part of a circular chain | With iteration on, the cell is worked out once from the values that the cells outside the range hold. | `other-ic-range-*`, `other-ic-interest-partial`, `circle-part*` |
| An old array formula that reads its own cells | Each cell is worked out after those it reads, so a running total over itself is no circle. A cell that needs itself puts the array on one: it shows one pass over zeros and then stays. With iteration on each pass reads the whole array as the last pass left it. | `creator-cse-*`, `array-own-cells*` |
| Its own cell in a record or an array criterion that is left out | DSUM and the other database functions read the field only in the records that meet the criteria, and SUMIF with a criterion for each cell reads only the rows that criterion selects. | `own-cell-left-out`, `own-cell-iterated` |
| A what-if table whose input cell is deleted | The table stays and shows `#REF!`, with `=TABLE(,#REF!)`. CalculateRowMajorOrder and Range.Calculate leave its cells. | `table-input-deleted*`, `table-range-calculate` |
| Sums near zero in a name | The last addition of a name's formula is adjusted near zero, also in an array of one element. | `near-zero-lambda` |
| The input cell of a what-if table during a trial | It holds the trial value and no formula: ISFORMULA is FALSE, FORMULATEXT #N/A, and SUBTOTAL counts it although a subtotal stands there. Hidden and filtered rows still count as such. | `ms-trialinput-*`, `cw-trialinput-*` |
| A what-if table whose input cell belongs to an array | All its cells show `#REF!` for as long as the input cell holds an array formula (dynamic or Ctrl+Shift+Enter, also of one cell or blocked) or lies in what one fills. | `gc-trialspill-*`, `trialarray-*` |
| When a what-if table calculates again | The input cell is no precedent of the table, and a change does not travel through cells that a volatile input cell makes calculate every time. The table keeps its values until its formulas or its row or column values are entered, a change reaches them another way, or everything is calculated. Then the whole table is calculated. | `other-trialform-*`, `trialstale-*`, `trialdue-*` |
| A what-if table over RAND | It was refused. Each cell draws its own numbers now, also through cells that do not read the input cell. | tests/acceptance.rs of calc-engine |
| Arrays in the trials of what-if tables and of the What-if view | A trial gives what an entry gives where arrays grow into one cell, where the changed cell stood in an array's way or in what it fills, for an array in one cell, and for SUBTOTAL over an array of subtotals. | `trialmeet-*`, tests/trials.rs of calc-host |
| A formula sorted past the edge of the sheet | A range with one end past the edge keeps its part on the sheet, as `=SUM(F1:F2)` for `=SUM(F1:F3)` one row up. With both ends past it is `#REF!`, as in a copy. | `creator-sortrefs-*` |
| Part of a spill copied under manual calculation | Until it is calculated the copy shows the values of all copied cells, as a spill of that size. | `other-spillpaste-*` |
| Names that follow a formula cut to another sheet | The other sheet gets the name only when the formula uses it as a name without its sheet, and neither that sheet nor the workbook has one. A text, INDIRECT, `Grid!UnitPrice` and a variable of LET take nothing along. | `other-cutname-*` |
| Long chains of spills that read each other's second cell | They all settle, however long the chain is. DNA Calc stopped after 32 rounds and refused the rest. | `gc-wave-*` |
| A minus directly before a zero | It is part of the number each time a formula is read: a file's `=--0` is `=-0` once opened. `=- 0` stays. | `signed-zeros` |
| A range written over every row or column | `=ROWS(A1:A1048576)` shows and saves as `=ROWS(A:A)`, and `A1:XFD1` as `1:1`, unless only one end is fixed. In memory it keeps both ends, so a fill down gives `#REF!` until the file is opened again. Inserted and deleted rows leave it whole. | `other-copyedge-*`, `wholelines-*` |
| Number formats under precision as displayed | Every format given calculates what is volatile, also of an empty cell or one that has the format already, but a formula whose format stays is not calculated. Setting the option again calculates everything. Under manual calculation it only rounds what the cells show, and what reads them waits. | `ms-showspill-*`, `showspill-general`, tests/manual_calculation.rs of calc-host |
| A table in the way of a spill | A formula outside a table spills over no cell of it, a blank one neither. A table that comes, goes or gets another size blocks the spill or lets it go, under manual calculation at the next calculation. | `ms-tablespill-*` |
| An entry right under a table | What a program writes over a filled cell joins the table as in a blank one. Every formula there makes a total row, also one that does not read the table. A number put in a total row becomes a text. A formula beside the headers names the new column `0`. | `ms-tableentry-*`, `entrytable-*` |
| An entry into a spill that waits | Under manual calculation the spill's formula shows `#SPILL!` at once and is not calculated, though its next result would leave that cell free. | `ms-stockresize-*`, `manualentry-*` |
| Filters and table sizes | A filtered table that gets another size keeps the rows it hides, and new rows show; the filter is not applied again. | `ms-filterresize-*` |
| Rows hidden by hand beside a filter | While a filter of the sheet has a condition, even one that hides nothing, every hidden row of the sheet counts as filtered, so SUBTOTAL 1 to 11 leaves it out. The filter at the time of the calculation decides, not when the row was hidden. The calculation that switching the filter off starts still counts it; the next one does not. | `ms-filterscope-*`, `ms-filterresize-hide`, `filterhide-*`, `cw-filtervolatile-*` |
| What a filter calculates | The readers of its data rows, to the last used column, blank cells with a format included: not of its header's row, nor of cells further right. Applying the filter again does so too, and hiding a hidden row again calculates that row's readers. A SUBTOTAL also runs when a formula it read runs, though that gives the same value. | `cw-filterband-*`, `ms-filterextent-*`, `ms-filterscope-repeat`, `cw-filtervolatile-selected` |
| Worksheet.Calculate under automatic calculation | Formulas that are up to date stay as they are, as with Range.Calculate. | `ms-filterscope-sheet` |
| Ranges that follow a table | When a table gets rows, a range over all its rows grows with it, in array formulas too. A reference to one cell stays, whatever else its formula holds. | `other-tablereach-*` |
| The `@` before a name | An ordinary formula shows it before every name but one cell or one constant, also before two areas, OFFSET and the name of a name. It stays as written when the name gets another definition. | `other-areaorder-*`, `nametext-*` |
| INDIRECT with the text of a name | It takes a name that writes its cell or range. One that works it out (a function, two areas, brackets, an intersection, another name) gives `#REF!`. | `other-areaorder-*`, `nametext-indirect` |
| Criteria of the database functions | A criterion that is a formula is worked out once for each record, with references from the first record, also through a name. | `ms-dbcriteria-*` |
| CELL("address") and CELL("color"), CELL("format") | Of several areas CELL takes the first. A trailing scaling comma groups nothing, so `0,` is F0. | `ms-cellformat-*`, `cellfile-codes` |
| What IFERROR, IFNA, SWITCH and IFS hand on | The chosen range stays a range for the function around them. As a fallback in an array it is read value by value and a blank stays blank, and as the last part of a LAMBDA it is the reference itself. | `ms-emptybranch-*`, `ms-reftext-*` |
| Names inside a name for a range across sheets | Through a name, a name in brackets or the name of a name, `North:South!B2` reaches all sheets. Written in brackets itself it does not: COUNT gives 0, SUM and SHEETS `#NAME?`. | `spanwrap-functions` |
| Names in a formula cut to another sheet | Only the names the formula itself uses are copied. The copy still points to the first sheet's own names, `=Sheet1!InitialCost*2`. | `cutnested-*` |
| A copied `Data!B2:Data!B3` | The second end keeps its sheet too. | `ms-reftext-copy`, `ms-reftext-fill` |
| The `@` before criteria | `=SUM(COUNTIFS(A1:A4,D1:D3,C1:C4,E1:E3))` shows it before every range used as a criterion, however many conditions there are. INDEX of a computed array at one position shows it before INDEX. | `ms-criteriaform-*` |

| Open | What Excel does | Workbooks |
|---|---|---|
| All data rows of a table deleted with their sheet rows | Excel deletes all rows but one, calculates, and empties the last without calculating. So a reader shows the last row's value until the next calculation. DNA Calc shows 0 at once. Automatic calculation only. | `list-rows-all-deleted` |
| A table that gets another size | Excel calculates only the formulas that need the table. SUBTOTAL over a filtered row that a shorter table shows again keeps its value until something it reads changes, or a full calculation. DNA Calc calculates every formula. | `ms-filterresize-shrink`, `ms-filterresize-regrow`, `filterhide-shrink` |
| SUMIF whose sum range is smaller than its range | Excel calculates it each time, as a volatile function (docs/architecture/VOLATILITY.md), and a SUBTOTAL in the same formula with it. DNA Calc does not. | `cw-filtervolatile-sumif` |
| CELL("format") of a format that a program set | The same format gives another code than from a file: `#,##0` is F0 and `R 0` is C0 when Excel's region is English (South Africa). DNA Calc gives the file's code in both cases. | `ms-cellformat-*`, `cellfile-codes` |
| WEEKNUM with a return type it does not know | Excel counts the week as the WEEKNUM before it in the calculation did, or gives `#NUM!` after some other date functions. DNA Calc refuses the formula. | `ms-weekstate-*` |
| Two arrays that grow into the same free cell at once | The array that has the cell keeps it. Otherwise neither the place nor the direction decides: the same change can end one way the first time and the other way the second. DNA Calc takes the first cell in row order. | `twospills-*`, `trialmeet-two-spills` |
| A what-if table whose blank row value frees the cell an array waits for | Excel keeps what the array showed in that trial after the table is done, so an array that is blocked shows its first value and no `#SPILL!`. DNA Calc shows `#SPILL!`. | `trialmeet-blocker` |
| Not looked at yet: subtotals of GROUPBY and PIVOTBY after a key changes | The order in which a subtotal adds its rows, how groups sort when no subtotals show, and which spelling a repeated label gets. See [the experiment](#groupby-and-pivotby-after-a-key-changes). | `ms-groupedit-*` |
| Not looked at yet: formulas that stop using their own value | What a circular formula shows after an edit takes its own cell out of the branch, or a ranked function no longer reads it. See [the experiment](#when-a-formula-stops-using-its-own-value). | `cw-loopoff-*`, `ms-distedit-*` |
| Not looked at yet: what-if tables that read another result | A table whose row, column or formula reads another what-if table or its own results. See [the experiment](#when-a-what-if-data-table-reads-another-result). | `cw-triallink-*`, `ms-trialself-*` |

## Further experiments

### When a tiebreaker refers to the result

Of 75 workbooks, 53 show differences and 22 are matching controls. The three smallest examples are [an unused sort key](ms-rankties-tiny/scenario.json), [two spills exchanging B2](ms-rankties-simple/scenario.json) and [a clear with no replacement value](ms-rankties-solo/scenario.json). Values below give Excel first, then DNA Calc. Repeated differences after calculation show how long an effect lasts.

**Which ties matter to a formula that sorts on its own result?**

[Microsoft](https://support.microsoft.com/en-us/excel/functions/sortby-function) describes ordering by one or more arrays. [DNA Calc's comparator](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) consults later keys on ties. That suggests a test for recalculation. Can a result change if its own value would only be needed to break a tie? These observations concern the entire calculation, including saved values and dependencies.

- Put 10 in B1 and `=INDEX(SORTBY(B1:B2,{1;2},1,D1:D2,1),1)` in D1. Both open at 10 with iteration off. Edit B1 to 12 at step 1. Excel returns 12 and DNA Calc keeps 10 through a full rebuild. [Enter the formula over zero](ms-rankties-written/scenario.json) and the first result is 10 versus 0. [Replace it with a direct link](ms-rankties-reset/scenario.json) and both update. Restoring the sort at step 4 gives 19 versus 0.
- [Use editable first keys](ms-rankties-pair/scenario.json). After the first edit the scores returned are 12 and 10. Tie the keys, change the other tiebreaker and edit the winning score to 19. Both hold their previous answers. Breaking the tie at step 5 gives 19 versus 10. [Tie before editing](ms-rankties-ties/scenario.json) and the first difference waits until step 5. [Open tied](ms-rankties-starttie/scenario.json) and it waits until step 2. [Reverse direction](ms-rankties-order/scenario.json) and Excel follows the other score from 20 to 23 while DNA Calc stays at 10.
- [D1](ms-rankties-adjacent/scenario.json), [D2](ms-rankties-middle/scenario.json) and [D3](ms-rankties-last/scenario.json) each return the first score in separate books. With rows 2 and 3 tied, a step 3 edit to 19 gives Excel results of 19, 12 and 12 respectively. With rows 1 and 2 tied, a step 6 edit to 25 gives 19, 19 and 25. DNA Calc keeps 10 in all three. Excel holds the previous score precisely when the cell containing the formula belongs to the tied pair. [Put it in a third key](ms-rankties-secondary/scenario.json) and the hold requires a tie in both earlier keys.
- [One binary step](ms-rankties-nearkey/scenario.json) matters. At equality Excel holds 12. At step 4, changing the second key value in column A to `1+2^-52` (`3ff0000000000001`) releases it to 19. At step 6, `1-2^-53` (`3fefffffffffffff`) selects the other row and returns 20. DNA Calc stays at 10. [Text differing only by case](ms-rankties-texttie/scenario.json) and [equal ranks](ms-rankties-ranks/scenario.json) both hold the score in Excel until the tie breaks.
- [Name the key](ms-rankties-named/scenario.json) or [use a legacy array formula](ms-rankties-legacy/scenario.json) and the first edit still gives 12 versus 10. Even [summing the sorted array](ms-rankties-sum/scenario.json) gives 32 versus 30. [Choose an independent key with IF](ms-rankties-choice/scenario.json) and the answers converge. Switch back and edit again for 12 versus 19.
- [Omit the second key](ms-rankties-only/scenario.json) or [add zero to its range](ms-rankties-arraykey/scenario.json) and the engines agree. [Use the result as the first key](ms-rankties-firstkey/scenario.json) and both hold 10. When SORTBY spills directly, both keep the first score at 10 if [the key includes the anchor](ms-rankties-spread/scenario.json). [Shift down one row](ms-rankties-spillchild/scenario.json) so only spill children overlap the key and the first edit gives 12 versus 10.

**Iteration and calculation scope**

- [Enable one iteration](ms-rankties-activate/scenario.json) and the automatic two-row example agrees throughout, including a switch to 20 when the other tiebreaker changes. In manual mode, calculating D1 alone gives 12 versus 10 at step 3 both [without iteration](ms-rankties-manualkey/scenario.json) and [with one iteration](ms-rankties-manualone/scenario.json). The next application calculation restores agreement only in the latter.
- [Link D1 to the winner in G1](ms-rankties-linkoff/scenario.json). Without iteration, both cells differ at the first edit. [With one iteration](ms-rankties-link/scenario.json), G1 reaches 12 in both engines while D1 reads 12 versus 10. Break the tie at step 6 for 12 versus 20 in D1, then edit again for 19 versus 12. Application calculation catches up. [Five iterations](ms-rankties-linkmany/scenario.json) agree throughout. [Spill all three scores](ms-rankties-all/scenario.json) and their sum is 62 versus 60 at step 4. [Allow one iteration](ms-rankties-whole/scenario.json) and the sum agrees while the link still lags for one step.

**Two lists exchange a cell**

[Dave Bruns](https://exceljet.net/formulas/filter-on-top-n-values) uses FILTER with a LARGE cutoff. [TrueCalc #700](https://github.com/truecalc/core/issues/700) compares MODE.MULT with Google Sheets. [GridCraft #2340](https://github.com/storytold/gridcraft/issues/2340) reports a spill remaining blocked after the competing array is cleared. Here the Windows Excel experiments change which list needs a second value while both formulas remain in place. [DNA Calc's evaluation order](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) suggested varying the reference between them.

- [Two top lists](ms-rankties-scores/scenario.json) exchange their cutoffs. B2 becomes 101 versus 11. [Break one tie for first and create another](ms-rankties-creates/scenario.json) and B2 becomes 102 versus 12. [Reverse which list reads the other](ms-rankties-transpose/scenario.json) and the difference moves to the return trip at step 3, with 12 versus 102. [Move a second mode](ms-rankties-modes/scenario.json) between samples and B2 becomes 6 versus 2. The corresponding independent [cutoffs](ms-rankties-simpletop/scenario.json), [ties](ms-rankties-tiefree/scenario.json) and [modes](ms-rankties-modesplain/scenario.json) all agree.
- Reduce this to B1 `=SEQUENCE(D1)+0*A2`, A2 `=SEQUENCE(1,3-D1,5)` and D1 set to 2. Change D1 to 1. Excel moves B2 from the column to the row and returns 6. DNA Calc retains the column and 2 through rebuild. [Remove the reference](ms-rankties-base/scenario.json), [move the row clear of the column](ms-rankties-apart/scenario.json) or [allow one iteration](ms-rankties-one/scenario.json) and the results agree. [Move two cells](ms-rankties-wide/scenario.json) and Excel returns 6 and 7 versus 3 and 4. [Change both starting values](ms-rankties-delta/scenario.json) and the combined total is 17 versus 33.
- [Identical values](ms-rankties-via/scenario.json) can hide a change of spill range. [Start both at 100](ms-rankties-splits/scenario.json) and B2 reads 101 in both engines at step 2. The column totals are 100 versus 201 and the row totals are 201 versus 100. [Derive the height from the width](ms-rankties-length/scenario.json) and Excel reports `#SPILL!` in A2 versus 100 at step 3.
- [Repeat the exchange](ms-rankties-back/scenario.json) and only the moves back to the row differ. [Reverse the reference](ms-rankties-opposite/scenario.json) and the first move to the column differs. [Read A2 with INDIRECT](ms-rankties-indirect/scenario.json) and the return trip still gives 101 versus 11. [Expand first](ms-rankties-separate/scenario.json) for `#SPILL!` versus 2 at B2, followed by 6 versus 2. [Shrink first](ms-rankties-shrink/scenario.json) for agreement.
- In manual mode [calculate the shrinking anchor](ms-rankties-single/scenario.json) before application calculation and both agree. [Calculate the expanding one](ms-rankties-target/scenario.json) first and step 4 gives 6 versus 2. [Calculate both together](ms-rankties-square/scenario.json) and B2 differs at step 5. Separate calls in [one order](ms-rankties-range/scenario.json) or [the other](ms-rankties-alternate/scenario.json) agree. [After application calculation](ms-rankties-reverse/scenario.json), recalculating the anchors separately restores agreement.
- Re-entering [the expanding formula](ms-rankties-anchor/scenario.json) leaves B2 different. Re-entering [the shrinking formula](ms-rankties-reader/scenario.json) leaves B2 briefly empty in DNA Calc, then calculation restores agreement. [Disable the reference with IF](ms-rankties-swapedge/scenario.json) or [write and clear a blocker](ms-rankties-enter/scenario.json) to recover.

**Clearing a spill child in manual mode**

[Microsoft](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) describes a nonempty cell blocking a spill. Here the operation clears a cell that already belongs to the result.

- Start with `=SEQUENCE(3)` in A1. Clearing A2 at step 2 immediately gives Excel `#SPILL!` in A1 and removes both children. DNA Calc keeps 1, 2 and 3. [Calculate the readers](ms-rankties-readclear/scenario.json) for `#SPILL!` versus 6 in the sum, TRUE versus FALSE in ISBLANK, 0 versus 2 in a direct link and 9 versus 0 in the error check. Calculating A2 alone leaves the difference. Calculating A1 restores the spill at step 6 and recalculating the readers restores agreement at step 7.
- [Clear beyond the end](ms-rankties-partial/scenario.json), [clear B2 in a matrix](ms-rankties-matrix/scenario.json) or [clear a second mode](ms-rankties-modeclear/scenario.json) for the same transient error. [Automatic mode](ms-rankties-auto/scenario.json), [clearing the whole spill](ms-rankties-entire/scenario.json), [entering zero](ms-rankties-zero/scenario.json) and [clearing that blocker](ms-rankties-undo/scenario.json) agree.
- [Try expanding B1 into B2 before clearing B2](ms-rankties-check/scenario.json). At step 4 the horizontal anchor A2 becomes `#SPILL!` versus 100. [Calculate B1 again before A2](ms-rankties-down/scenario.json) and the newly calculated B2 reader gives 11 versus 0 at step 7. Application calculation restores agreement. [Recalculate A2 before clearing](ms-rankties-later/scenario.json) or [write 42](ms-rankties-nonempty/scenario.json) and both agree.

Separate trials in which two arrays grew into an initially empty cell gave inconsistent Excel results on reopening. Those trials are excluded.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-rankties-activate --case ms-rankties-adjacent --case ms-rankties-all --case ms-rankties-alternate --case ms-rankties-anchor --case ms-rankties-apart --case ms-rankties-arraykey --case ms-rankties-auto --case ms-rankties-back --case ms-rankties-base --case ms-rankties-check --case ms-rankties-choice --case ms-rankties-creates --case ms-rankties-delta --case ms-rankties-down --case ms-rankties-enter --case ms-rankties-entire --case ms-rankties-firstkey --case ms-rankties-indirect --case ms-rankties-last --case ms-rankties-later --case ms-rankties-legacy --case ms-rankties-length --case ms-rankties-link --case ms-rankties-linkmany --case ms-rankties-linkoff --case ms-rankties-manualkey --case ms-rankties-manualone --case ms-rankties-matrix --case ms-rankties-middle --case ms-rankties-modeclear --case ms-rankties-modes --case ms-rankties-modesplain --case ms-rankties-named --case ms-rankties-nearkey --case ms-rankties-nonempty --case ms-rankties-one --case ms-rankties-only --case ms-rankties-opposite --case ms-rankties-order --case ms-rankties-pair --case ms-rankties-partial --case ms-rankties-range --case ms-rankties-ranks --case ms-rankties-readclear --case ms-rankties-reader --case ms-rankties-reset --case ms-rankties-reverse --case ms-rankties-scores --case ms-rankties-secondary --case ms-rankties-separate --case ms-rankties-shrink --case ms-rankties-simple --case ms-rankties-simpletop --case ms-rankties-single --case ms-rankties-solo --case ms-rankties-spillchild --case ms-rankties-splits --case ms-rankties-spread --case ms-rankties-square --case ms-rankties-starttie --case ms-rankties-sum --case ms-rankties-swapedge --case ms-rankties-target --case ms-rankties-texttie --case ms-rankties-tiefree --case ms-rankties-ties --case ms-rankties-tiny --case ms-rankties-transpose --case ms-rankties-undo --case ms-rankties-via --case ms-rankties-whole --case ms-rankties-wide --case ms-rankties-written --case ms-rankties-zero --out target/rankties
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 75 workbooks and 604 states. Of 2,319 formula readings, 1,634 matched and 685 differed. A fresh Excel session reproduced all 604 states in 75 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-activate](ms-rankties-activate/scenario.json) | Allow one iteration during the same tie and score changes. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-adjacent](ms-rankties-adjacent/scenario.json) | Put the result first in a three-row key and tie each neighbouring pair in turn. | 18 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-all](ms-rankties-all/scenario.json) | Link a three-row sorted spill to its own second key and total the result. | 16 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-alternate](ms-rankties-alternate/scenario.json) | Calculate the expanding and then the shrinking anchor individually. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-anchor](ms-rankties-anchor/scenario.json) | Re-enter the expanding formula after the edit, then calculate. | 30 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-apart](ms-rankties-apart/scenario.json) | Move the horizontal result out of the path of the vertical result. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-arraykey](ms-rankties-arraykey/scenario.json) | Add zero to the second key and repeat the tie and score changes. | 0 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-auto](ms-rankties-auto/scenario.json) | Clear the same child with automatic calculation. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-back](ms-rankties-back/scenario.json) | Exchange the same cell six times and inspect both spill sums after each edit. | 30 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-base](ms-rankties-base/scenario.json) | Remove the zero times A2 term and exchange B2 again. | 0 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-check](ms-rankties-check/scenario.json) | Attempt expansion into B2 before clearing it and calculating readers. | 5 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-choice](ms-rankties-choice/scenario.json) | Switch the second key between a self-reference and a separate range, then switch back. | 8 | 0 |
| [Dave Bruns / Filter on top n values](https://exceljet.net/formulas/filter-on-top-n-values) | [ms-rankties-creates](ms-rankties-creates/scenario.json) | Break a tie for first place in one list and create one in the other. | 25 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-delta](ms-rankties-delta/scenario.json) | Change both starting values and the sizes in one edit and sum each spill. | 24 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-down](ms-rankties-down/scenario.json) | After clearing B2, calculate the blocked anchor before its neighbour. | 9 | 0 |
| [GridCraft / Issue 2340](https://github.com/storytold/gridcraft/issues/2340) | [ms-rankties-enter](ms-rankties-enter/scenario.json) | Write a blocker over the shared cell, calculate and clear it. | 6 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-entire](ms-rankties-entire/scenario.json) | Clear the complete spill including the anchor. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-firstkey](ms-rankties-firstkey/scenario.json) | Move the result into the first key and repeat the edits. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-indirect](ms-rankties-indirect/scenario.json) | Read the neighbouring anchor through INDIRECT on the return trip. | 20 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-last](ms-rankties-last/scenario.json) | Put the result last in the same key while still returning the first score. | 18 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-later](ms-rankties-later/scenario.json) | Recalculate the current owner before clearing B2. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-legacy](ms-rankties-legacy/scenario.json) | Use a single-cell legacy array formula for the winning score. | 14 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-length](ms-rankties-length/scenario.json) | Derive the height from the width of the neighbouring spill. | 8 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-link](ms-rankties-link/scenario.json) | Enable one iteration and check the winner, its link and twice the linked value separately. | 6 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-linkmany](ms-rankties-linkmany/scenario.json) | Increase the limit to five iterations while keeping the linked winner and edits. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-linkoff](ms-rankties-linkoff/scenario.json) | Feed a scalar winning score back through another formula with iteration disabled. | 30 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-manualkey](ms-rankties-manualkey/scenario.json) | Calculate only the result after a manual edit, then widen calculation scope. | 8 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-manualone](ms-rankties-manualone/scenario.json) | Repeat the manual calculation with one iteration enabled. | 1 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-matrix](ms-rankties-matrix/scenario.json) | Clear just B2 in a two-column result and recalculate the readers. | 6 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-middle](ms-rankties-middle/scenario.json) | Put the result in the middle of the same key and tie each adjacent pair. | 18 | 0 |
| [Microsoft / MODE.MULT function](https://support.microsoft.com/en-us/excel/functions/mode-mult-function) | [ms-rankties-modeclear](ms-rankties-modeclear/scenario.json) | Clear the second of two modes and recalculate the spill readers. | 6 | 0 |
| [TrueCalc / Issue 700](https://github.com/truecalc/core/issues/700) | [ms-rankties-modes](ms-rankties-modes/scenario.json) | Switch the second mode from one list to the other with a reference between them. | 20 | 0 |
| [Microsoft / MODE.MULT function](https://support.microsoft.com/en-us/excel/functions/mode-mult-function) | [ms-rankties-modesplain](ms-rankties-modesplain/scenario.json) | Switch the second mode between independent MODE.MULT results. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-named](ms-rankties-named/scenario.json) | Use a workbook name for the result and its fellow tiebreaker. | 8 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-nearkey](ms-rankties-nearkey/scenario.json) | Break a tie by the smallest binary step above and below one and edit the winning score. | 20 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-nonempty](ms-rankties-nonempty/scenario.json) | Write 42 after the blocked expansion and then calculate. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-one](ms-rankties-one/scenario.json) | Enable a single iteration before shrinking the vertical result. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-only](ms-rankties-only/scenario.json) | Omit the second key and repeat the edits. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-opposite](ms-rankties-opposite/scenario.json) | Reverse the reference so the horizontal result reads the vertical one. | 8 | 0 |
| [Microsoft / SORTBY function](https://support.microsoft.com/en-us/excel/functions/sortby-function) | [ms-rankties-order](ms-rankties-order/scenario.json) | Reverse the primary order and edit the new winner before creating a tie. | 9 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-pair](ms-rankties-pair/scenario.json) | Edit a score, tie the first keys, edit both a tiebreaker and a score, then break the tie. | 8 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-partial](ms-rankties-partial/scenario.json) | Clear from the middle of the result through the first empty cell below it. | 6 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-range](ms-rankties-range/scenario.json) | Calculate the shrinking and then the expanding anchor individually. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-ranks](ms-rankties-ranks/scenario.json) | Use the ascending RANK.EQ array as the first key and create a joint first place. | 14 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-readclear](ms-rankties-readclear/scenario.json) | Recalculate readers, the cleared child and the anchor separately. | 20 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-reader](ms-rankties-reader/scenario.json) | Re-enter the shrinking formula after the edit, then calculate. | 13 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-reset](ms-rankties-reset/scenario.json) | Temporarily substitute a direct score reference and then restore the original formula. | 5 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-reverse](ms-rankties-reverse/scenario.json) | Calculate the application first, then the two anchors separately. | 15 | 0 |
| [Dave Bruns / Filter on top n values](https://exceljet.net/formulas/filter-on-top-n-values) | [ms-rankties-scores](ms-rankties-scores/scenario.json) | Exchange top-one and top-two lists with a reference between the two FILTER results. | 20 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-secondary](ms-rankties-secondary/scenario.json) | Use the result in a third key, tie the first two keys separately and together, then release one. | 20 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-separate](ms-rankties-separate/scenario.json) | Expand across the occupied cell before shrinking the previous result. | 30 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-shrink](ms-rankties-shrink/scenario.json) | Shrink before expanding across the same cell. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-simple](ms-rankties-simple/scenario.json) | Shrink the vertical result as the horizontal result it reads expands into B2. | 6 | 0 |
| [Dave Bruns / Filter on top n values](https://exceljet.net/formulas/filter-on-top-n-values) | [ms-rankties-simpletop](ms-rankties-simpletop/scenario.json) | Change both LARGE cutoffs with independent FILTER results. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-single](ms-rankties-single/scenario.json) | Calculate only the shrinking anchor before application calculation. | 0 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-solo](ms-rankties-solo/scenario.json) | Clear only A2 in a three-cell spill in manual mode. | 1 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-spillchild](ms-rankties-spillchild/scenario.json) | Shift the second key down to include the spill children and exclude the anchor. | 14 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-splits](ms-rankties-splits/scenario.json) | Start both sequences at 100 and read the two totals when the common value is unchanged. | 16 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-spread](ms-rankties-spread/scenario.json) | Return the sorted column directly and include its anchor in the second key. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-square](ms-rankties-square/scenario.json) | Calculate both anchors in a single rectangle after changing direction. | 22 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-starttie](ms-rankties-starttie/scenario.json) | Start tied, change a score, break the tie and then repeat. | 7 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-sum](ms-rankties-sum/scenario.json) | Sum the sorted scores in the second key even though order cannot change the total. | 8 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-swapedge](ms-rankties-swapedge/scenario.json) | Switch off only the reference to the expanding formula and then restore it. | 6 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-target](ms-rankties-target/scenario.json) | Calculate only the expanding anchor before application calculation. | 24 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-texttie](ms-rankties-texttie/scenario.json) | Change the first two text keys to differ only by case, then separate them. | 14 | 0 |
| [Dave Bruns / Filter on top n values](https://exceljet.net/formulas/filter-on-top-n-values) | [ms-rankties-tiefree](ms-rankties-tiefree/scenario.json) | Exchange the same ties without a reference between the lists. | 0 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-ties](ms-rankties-ties/scenario.json) | Make a tie before editing either score and release it after two edits. | 4 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-tiny](ms-rankties-tiny/scenario.json) | Edit the only score with the result in the second key and distinct constant first keys. | 3 | 0 |
| [Dave Bruns / Filter on top n values](https://exceljet.net/formulas/filter-on-top-n-values) | [ms-rankties-transpose](ms-rankties-transpose/scenario.json) | Reverse which list reads the other when the tie changes sides. | 5 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-undo](ms-rankties-undo/scenario.json) | Clear a zero that already blocks the spill and check the readers. | 0 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-via](ms-rankties-via/scenario.json) | Give both spills identical values at B2 and compare the spill ranges. | 6 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-whole](ms-rankties-whole/scenario.json) | Allow one iteration with the linked three-row spill and check the link after calculation. | 2 | 0 |
| [DNA Calc / Evaluation order of competing arrays](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L3071-L3081) | [ms-rankties-wide](ms-rankties-wide/scenario.json) | Move two adjacent cells from a rectangle to a row in one edit. | 18 | 0 |
| [DNA Calc / Comparing sort keys](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/arrays.rs#L675-L699) | [ms-rankties-written](ms-rankties-written/scenario.json) | Enter the self-referencing formula over zero before editing the score. | 7 | 0 |
| [Microsoft / Obstructed spill ranges](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-rankties-zero](ms-rankties-zero/scenario.json) | Write a real zero to the child instead of clearing it. | 0 | 0 |

### What happens between two WEEKNUM calls

[Microsoft](https://support.microsoft.com/en-us/excel/functions/weeknum-function) specifies `#NUM!` for a return type outside the documented range. The [earlier experiment](ms-weekstate-dates/scenario.json) put several formulas containing WEEKNUM on the same sheet. [DNA Calc checks whether a formula is the only one using this state](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L10027-L10035). Here we put both calls in **one formula** and keep other week calculations out of the workbook. We can now compare actual return values in cases that previously produced refusals.

**A day shift multiplied by zero changes the result.** In [two cells](ms-weekmask-minimal/scenario.json), B1 is 1 and F1 is

```excel
=0*WEEKNUM(44928,2)+0*WORKDAY(44928,B1)+WEEKNUM(44928,99)
```

Excel opens with `#NUM!` and DNA Calc with 2. Change B1 to 0 and both return 2. Change it back to 1 and the original difference returns, even after full calculation and rebuild. [Replace WORKDAY with B1](ms-weekmask-neutral/scenario.json) and both return 2 throughout.

In the tests below, a valid first call sets up a Monday or Sunday start. For serial 44928 those produce week 2 or 1 respectively. Most tests change the last return type from 21 to 99 at step 1 and restore 21 at the end. Throughout this section the first result is Excel’s and the second is DNA Calc’s. When the intervening calculation itself can fail, IFERROR supplies zero for it. The observations describe this Excel build and evaluation order.

**Order, day count and calculation scope**

- [Change the return type](ms-weekmask-noskip/scenario.json) and F1 goes from 1 in both engines to `#NUM!` versus 2. A zero shift gives 2 in both. Restore one day and change the first call to Sunday. Now F1 gives `#NUM!` versus 1. [Return type −1](ms-weekmask-minus/scenario.json) also differs. [ISOWEEKNUM first](ms-weekmask-isoseed/scenario.json) gives the same error versus 2 for a one-day shift.
- [Start with zero](ms-weekmask-zero/scenario.json). At −0.5 the result is `#NUM!` versus 2. At +0.5 it is 2 in both. [WORKDAY.INTL](ms-weekmask-workintl/scenario.json) also distinguishes zero from a whole day. [An invalid start date](ms-weekmask-baddate/scenario.json) restores agreement until a valid date is entered again.
- Move WORKDAY [before the first call](ms-weekmask-reorder/scenario.json) or [after the last](ms-weekmask-startlate/scenario.json) and all readings agree. [A defined name](ms-weekmask-defined/scenario.json) and [LET](ms-weekmask-uselet/scenario.json) retain the effect. [Read the same date from a separate cell](ms-weekmask-separate/scenario.json) and both engines agree.
- [Manual mode](ms-weekmask-hand/scenario.json) first differs when calculating F1 at step 3. With zero days, sheet calculation at step 5 gives 2 in both. With one day, application calculation at step 7 gives `#NUM!` versus 2. [Full calculation and rebuild](ms-weekmask-proof/scenario.json) preserve the difference until the shift becomes zero.

**Where the holidays come from**

[IronCalc #629](https://github.com/ironcalc/IronCalc/issues/629) discusses weekend types, [#1343](https://github.com/ironcalc/IronCalc/issues/1343) covers blank holiday arguments and [BetterOffice #3763](https://github.com/openooxml/betteroffice/issues/3763) describes shifts from weekends and dates given as text. Our ordinary calendar comparisons covered these inputs. The tests here ask a separate question about the next WEEKNUM.

- With no holidays, [NETWORKDAYS](ms-weekmask-nohol/scenario.json) gives a final `#NUM!` versus 2, while [NETWORKDAYS.INTL](ms-weekmask-none/scenario.json) gives 2 in both. An [invalid end date](ms-weekmask-badenddate/scenario.json) removes the difference in the first case.
- With NETWORKDAYS.INTL, [omit the last argument after a comma](ms-weekmask-missing/scenario.json) or [pass a number](ms-weekmask-bare/scenario.json) and the week numbers agree. [A blank cell](ms-weekmask-blank/scenario.json) or [a one-element array](ms-weekmask-ar/scenario.json) gives `#NUM!` versus 2.
- [C1](ms-weekmask-ref/scenario.json) and [INDEX returning C1](ms-weekmask-index/scenario.json) give `#NUM!` versus 2 with a valid holiday. F2 reports error type 6 versus zero and F3 gives 1 versus 3. A negative serial or `#N/A` in C1 restores agreement. [C1+0](ms-weekmask-val/scenario.json) agrees throughout. [Switch from C1 to C1+0 and back](ms-weekmask-pick/scenario.json) to turn the difference off and on without changing the date. [VSTACK of C1](ms-weekmask-pointstack/scenario.json) still differs with the invalid inputs. [A two-cell range](ms-weekmask-double/scenario.json) agrees on those inputs.
- [Change the weekend code to 9](ms-weekmask-cell/scenario.json) and both give 2. Restore a valid code after changing the first call to Sunday and the split is `#NUM!` versus 1. [WORKDAY.INTL with one day](ms-weekmask-wknuml/scenario.json) follows this pattern. [With zero days](ms-weekmask-wknul/scenario.json) all readings match.
- For [WORKDAY](ms-weekmask-basicbad/scenario.json) and [WORKDAY.INTL](ms-weekmask-onebad/scenario.json), a negative holiday keeps the difference. A single `#N/A` holiday restores agreement. Put the same error first in a two-cell range and both [WORKDAY](ms-weekmask-rangebad/scenario.json) and [WORKDAY.INTL](ms-weekmask-manybad/scenario.json) retain the split.

**COUNTIF can change the number even when there is no error**

- In the [smallest example](ms-weekmask-literal/scenario.json), `=0*WEEKNUM(44928,2)+0*COUNTIF(C1,3)+WEEKNUM(44928,99)` gives **1 in Excel and 2 in DNA Calc**. It does so with or without a match in C1. [COUNTIFS](ms-weekmask-control/scenario.json) gives 2 in both. [Switch between those functions](ms-weekmask-conditional/scenario.json) and the Excel result goes from 1 to 2 and back while DNA Calc stays at 2.
- [Walk 1–9 January 2023](ms-weekmask-weekwalk/scenario.json). The results agree on Sunday 1 January. They give 1 versus 2 on 2–7 January, both return 2 on Sunday 8 January and give 2 versus 3 the next day. [Start with Sunday](ms-weekmask-sunday/scenario.json) and the same walk agrees throughout. [Extend the dates](ms-weekmask-reader/scenario.json) and serial 45000 gives 11 versus 12. [Vary the first return type](ms-weekmask-countif/scenario.json) at serial 44928 and the difference appears for 2, 21 and 11, disappearing for 1 and 17.
- A [two-cell column](ms-weekmask-flat/scenario.json) gives 1 versus 2. A [two-cell row](ms-weekmask-across/scenario.json) gives `#NUM!` versus 2. [Change the rectangle with INDEX](ms-weekmask-shapeshift/scenario.json). Excel gives 1 for one cell, `#NUM!` for both a row and a square, then 1 for a column and one cell. DNA Calc gives 2 throughout those steps. [Leave the additional columns blank](ms-weekmask-entire/scenario.json) and Excel still returns `#NUM!`. [Switch the reference with IF](ms-weekmask-iftest/scenario.json) or [edit the formula](ms-weekmask-change/scenario.json) to reproduce the transition.
- [Change the criterion](ms-weekmask-criteria/scenario.json) from a comparison to a number, text and a wildcard. The difference persists. COUNTIFS with one condition agrees on [one](ms-weekmask-counts/scenario.json) or [two columns](ms-weekmask-rectcount/scenario.json). [Add a condition](ms-weekmask-several/scenario.json), even [repeat the same one](ms-weekmask-same/scenario.json), and F1 gives `#NUM!` versus 2.
- [SUMIF](ms-weekmask-totals/scenario.json) gives `#NUM!` versus 2. [SUMIFS with one condition](ms-weekmask-more/scenario.json) agrees. [Repeat that condition](ms-weekmask-paired/scenario.json) and the error difference returns. [Switch from COUNTIF to SUMIF](ms-weekmask-choosefunc/scenario.json) and Excel changes from 1 to `#NUM!` while DNA Calc retains 2.
- Place COUNTIF [before](ms-weekmask-order/scenario.json) or [after](ms-weekmask-prior/scenario.json) the two calls, [repeat the valid WEEKNUM](ms-weekmask-again/scenario.json) after counting, or [read the count from E1](ms-weekmask-external/scenario.json) and the results match. With both functions between the calls, [WORKDAY then COUNTIF](ms-weekmask-before/scenario.json) gives 1 versus 2. [Reverse them](ms-weekmask-after/scenario.json) and the result is `#NUM!` versus 2.
- [Calculate just F1 in manual mode](ms-weekmask-later/scenario.json) and the 1 versus 2 difference appears at step 3. Calculate F2 at step 4 and it gives 2 versus 3. Editing the data and calculating the sheet leaves both differences. Changing the first return type to 1 and calculating the application restores agreement.

**SUBTOTAL and AGGREGATE**

- [SUBTOTAL 109](ms-weekmask-subtotal/scenario.json) and [AGGREGATE with hidden rows skipped](ms-weekmask-agg/scenario.json) give `#NUM!` versus 2 before hiding a row. Hide, repeated Hide and Show preserve the difference. [Apply and remove AutoFilter](ms-weekmask-tree/scenario.json) and it persists there too. [SUM](ms-weekmask-sum/scenario.json) agrees throughout the visibility changes.
- [Select SUM instead of SUBTOTAL](ms-weekmask-switch/scenario.json) with the inputs unchanged and both return 2. [Change the SUBTOTAL function number](ms-weekmask-function/scenario.json) from 109 to invalid 12. The intervening error is caught and both give 2. A valid 3 brings back the difference.

**Other date calculations and text conversion**

- [Change YEARFRAC's basis](ms-weekmask-yearfrac/scenario.json). Codes 1, 0, 2 and 4 leave `#NUM!` versus 2. With invalid basis 5, both return 2. Restore a valid basis after changing the earlier call to Sunday and the final result gives `#NUM!` versus 1. [Change the end date](ms-weekmask-yearerror/scenario.json) to −1 or an error with basis 2 and the difference remains. [DAYS360](ms-weekmask-ordinary/scenario.json) and [DATEDIF](ms-weekmask-birth/scenario.json) agree across their edits. [EDATE](ms-weekmask-monthstart/scenario.json) gives `#NUM!` in both engines with type 99.
- [COUPDAYS](ms-weekmask-coup/scenario.json) and [XNPV](ms-weekmask-xnpvalue/scenario.json) retain the difference even with an invalid date. [DURATION](ms-weekmask-duration/scenario.json) agrees on those invalid inputs and differs with a valid date. [NPV](ms-weekmask-npvalue/scenario.json) agrees throughout.
- [Change just the type](ms-weekmask-valueif/scenario.json) in `0*IFERROR(IF(B1,"1",1),0)`. Text gives `#NUM!` versus 2 and the number gives 2 in both. [Use a cell](ms-weekmask-identity/scenario.json) and both numeric text and date text cause the split. A number and TRUE agree. [Take the length](ms-weekmask-len/scenario.json) or [use NUMBERVALUE](ms-weekmask-numbervalue/scenario.json) and only the numeric cell produces the difference. [VALUE](ms-weekmask-valueop/scenario.json) differs on all five inputs and [SUM](ms-weekmask-wrapped/scenario.json) agrees on all five.
- Compare [DATEVALUE](ms-weekmask-datevalue/scenario.json) and [VALUE](ms-weekmask-textnum/scenario.json) on the same strings, including `2023-01-02`. Only VALUE changes the final week reading between engines. [Multiply a TEXT result by zero](ms-weekmask-formatted/scenario.json) for `#NUM!` versus 2. [Take its length first](ms-weekmask-stringlen/scenario.json) for 2 in both. These readings used the recorded en-ZA settings.

**Schedules calculated as arrays**

[Dave Bruns](https://exceljet.net/formulas/sequence-of-workdays) supplies SEQUENCE to WORKDAY.INTL, and [his other example](https://exceljet.net/formulas/list-workdays-between-dates) filters a sequence of dates. We changed the length of a schedule between the two week calls.

- Put [SEQUENCE inside WORKDAY](ms-weekmask-daysarray/scenario.json) or [TAKE in its holiday argument](ms-weekmask-shrink/scenario.json). Both the empty and nonempty paths leave the final week result at `#NUM!` versus 2 with a Monday start, or `#NUM!` versus 1 with Sunday. [SUM of a range](ms-weekmask-simple/scenario.json) agrees. [Stack](ms-weekmask-stack/scenario.json) or [sort](ms-weekmask-sort/scenario.json) those numbers before summing and F1 differs.

Of the 94 workbooks, 67 differed and 27 matched throughout. No operation was refused. These counts include repeated observations of the same behaviour. Some exploratory array calculations changed across Excel sessions. We excluded those cases from the report and totals.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-weekmask-across --case ms-weekmask-after --case ms-weekmask-again --case ms-weekmask-agg --case ms-weekmask-ar --case ms-weekmask-baddate --case ms-weekmask-badenddate --case ms-weekmask-bare --case ms-weekmask-basicbad --case ms-weekmask-before --case ms-weekmask-birth --case ms-weekmask-blank --case ms-weekmask-cell --case ms-weekmask-change --case ms-weekmask-choosefunc --case ms-weekmask-conditional --case ms-weekmask-control --case ms-weekmask-countif --case ms-weekmask-counts --case ms-weekmask-coup --case ms-weekmask-criteria --case ms-weekmask-datevalue --case ms-weekmask-daysarray --case ms-weekmask-defined --case ms-weekmask-double --case ms-weekmask-duration --case ms-weekmask-entire --case ms-weekmask-external --case ms-weekmask-flat --case ms-weekmask-formatted --case ms-weekmask-function --case ms-weekmask-hand --case ms-weekmask-identity --case ms-weekmask-iftest --case ms-weekmask-index --case ms-weekmask-isoseed --case ms-weekmask-later --case ms-weekmask-len --case ms-weekmask-literal --case ms-weekmask-manybad --case ms-weekmask-minimal --case ms-weekmask-minus --case ms-weekmask-missing --case ms-weekmask-monthstart --case ms-weekmask-more --case ms-weekmask-neutral --case ms-weekmask-nohol --case ms-weekmask-none --case ms-weekmask-noskip --case ms-weekmask-npvalue --case ms-weekmask-numbervalue --case ms-weekmask-onebad --case ms-weekmask-order --case ms-weekmask-ordinary --case ms-weekmask-paired --case ms-weekmask-pick --case ms-weekmask-pointstack --case ms-weekmask-prior --case ms-weekmask-proof --case ms-weekmask-rangebad --case ms-weekmask-reader --case ms-weekmask-rectcount --case ms-weekmask-ref --case ms-weekmask-reorder --case ms-weekmask-same --case ms-weekmask-separate --case ms-weekmask-several --case ms-weekmask-shapeshift --case ms-weekmask-shrink --case ms-weekmask-simple --case ms-weekmask-sort --case ms-weekmask-stack --case ms-weekmask-startlate --case ms-weekmask-stringlen --case ms-weekmask-subtotal --case ms-weekmask-sum --case ms-weekmask-sunday --case ms-weekmask-switch --case ms-weekmask-textnum --case ms-weekmask-totals --case ms-weekmask-tree --case ms-weekmask-uselet --case ms-weekmask-val --case ms-weekmask-valueif --case ms-weekmask-valueop --case ms-weekmask-weekwalk --case ms-weekmask-wknul --case ms-weekmask-wknuml --case ms-weekmask-workintl --case ms-weekmask-wrapped --case ms-weekmask-xnpvalue --case ms-weekmask-yearerror --case ms-weekmask-yearfrac --case ms-weekmask-zero --out target/weekmask
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 94 workbooks and 770 states. Of 1,369 formula readings, 1,031 matched and 338 differed. A fresh Excel session reproduced all 770 states in 94 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-across](ms-weekmask-across/scenario.json) | Count two cells across one row. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-after](ms-weekmask-after/scenario.json) | Reverse the order of COUNTIF and WORKDAY. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-again](ms-weekmask-again/scenario.json) | Repeat the valid WEEKNUM call immediately after COUNTIF. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-agg](ms-weekmask-agg/scenario.json) | Use AGGREGATE with an option to skip hidden rows. | 10 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-ar](ms-weekmask-ar/scenario.json) | Put that serial in a one-element array. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-baddate](ms-weekmask-baddate/scenario.json) | Change the start date from a valid date to a negative serial and then an error. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-badenddate](ms-weekmask-badenddate/scenario.json) | Invalidate the end of the period passed to NETWORKDAYS. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-bare](ms-weekmask-bare/scenario.json) | Pass a single holiday serial directly. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-basicbad](ms-weekmask-basicbad/scenario.json) | Replace a single holiday with an invalid serial, then an error. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-before](ms-weekmask-before/scenario.json) | Evaluate WORKDAY before COUNTIF between the two week calls. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-birth](ms-weekmask-birth/scenario.json) | Use DATEDIF with a changing second date. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-blank](ms-weekmask-blank/scenario.json) | Supply one empty holiday cell, fill it and clear it again. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-cell](ms-weekmask-cell/scenario.json) | Change the weekend code while passing one holiday cell. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-change](ms-weekmask-change/scenario.json) | Rewrite the same count to point across and then down. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-choosefunc](ms-weekmask-choosefunc/scenario.json) | Select COUNTIF or SUMIF with the same inputs. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-conditional](ms-weekmask-conditional/scenario.json) | Switch between COUNTIF and COUNTIFS inside one formula. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-control](ms-weekmask-control/scenario.json) | Use COUNTIFS with the same single condition. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-countif](ms-weekmask-countif/scenario.json) | Switch the initial return type among 1, 2, 21, 11 and 17 with COUNTIF in between. | 8 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-counts](ms-weekmask-counts/scenario.json) | Use COUNTIFS with one condition and the same edits. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-coup](ms-weekmask-coup/scenario.json) | Change the maturity date used by COUPDAYS. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-criteria](ms-weekmask-criteria/scenario.json) | Vary a COUNTIF criterion among comparison, number, literal text and wildcard. | 10 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-datevalue](ms-weekmask-datevalue/scenario.json) | Read a date string, a numeric string and ordinary text with DATEVALUE. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-daysarray](ms-weekmask-daysarray/scenario.json) | Pass the sequence to WORKDAY before summing it. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-defined](ms-weekmask-defined/scenario.json) | Refer to the intervening WORKDAY through a workbook name. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-double](ms-weekmask-double/scenario.json) | Invalidate a holiday in a two-cell range passed to NETWORKDAYS.INTL. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-duration](ms-weekmask-duration/scenario.json) | Pass the same maturity date to DURATION. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-entire](ms-weekmask-entire/scenario.json) | Count a wider rectangle with values in the first column only. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-external](ms-weekmask-external/scenario.json) | Read the count from a separate cell. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-flat](ms-weekmask-flat/scenario.json) | Count two cells down one column. | 1 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-formatted](ms-weekmask-formatted/scenario.json) | Pass the output of TEXT directly into the multiplication. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-function](ms-weekmask-function/scenario.json) | Switch SUBTOTAL among valid and invalid function numbers. | 8 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-hand](ms-weekmask-hand/scenario.json) | Calculate only F1 in manual mode, then calculate the sheet with no shift and the application with a shift. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-identity](ms-weekmask-identity/scenario.json) | Multiply the cell result by zero. Supply a date string, a number, numeric text, the date string again and TRUE. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-iftest](ms-weekmask-iftest/scenario.json) | Select a two-cell column or a two-cell row with IF. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-index](ms-weekmask-index/scenario.json) | Pass the reference returned by INDEX. | 9 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-isoseed](ms-weekmask-isoseed/scenario.json) | Start with ISOWEEKNUM and vary the intervening day shift. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-later](ms-weekmask-later/scenario.json) | In manual mode calculate F1, then F2, then the sheet and finally the application. | 9 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-len](ms-weekmask-len/scenario.json) | Take the length of the same inputs before multiplication. | 1 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-literal](ms-weekmask-literal/scenario.json) | Count one cell between calls with return types 2 and 99. Remove the match and restore it. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-manybad](ms-weekmask-manybad/scenario.json) | Place the same holiday error in the first of two cells. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-minimal](ms-weekmask-minimal/scenario.json) | Toggle a zero-weight WORKDAY call between one working day and no shift. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-minus](ms-weekmask-minus/scenario.json) | Use a negative return type instead of 99. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-missing](ms-weekmask-missing/scenario.json) | Leave the last argument explicitly empty. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-monthstart](ms-weekmask-monthstart/scenario.json) | Use EDATE with a changing month count. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-more](ms-weekmask-more/scenario.json) | Change SUMIF to SUMIFS with one condition. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-neutral](ms-weekmask-neutral/scenario.json) | Substitute the same day count directly and toggle it again. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-nohol](ms-weekmask-nohol/scenario.json) | Count an interval using NETWORKDAYS with no holidays. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-none](ms-weekmask-none/scenario.json) | Omit holidays from NETWORKDAYS.INTL and try valid and invalid weekend codes. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-noskip](ms-weekmask-noskip/scenario.json) | Set the return type to 99, change the day count twice and then change the earlier week start. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-npvalue](ms-weekmask-npvalue/scenario.json) | Use NPV on the same two cells used as dates in XNPV. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-numbervalue](ms-weekmask-numbervalue/scenario.json) | Use NUMBERVALUE on the changing input. | 1 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-onebad](ms-weekmask-onebad/scenario.json) | Test a single erroneous holiday in WORKDAY.INTL. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-order](ms-weekmask-order/scenario.json) | Run COUNTIF before the first WEEKNUM. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-ordinary](ms-weekmask-ordinary/scenario.json) | Supply the same end dates to DAYS360. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-paired](ms-weekmask-paired/scenario.json) | Repeat the same criterion and range in SUMIFS. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-pick](ms-weekmask-pick/scenario.json) | Switch between C1 and C1+0 inside IF without changing the holiday. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-pointstack](ms-weekmask-pointstack/scenario.json) | Put C1 into a one-element VSTACK and repeat the edits. | 15 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-prior](ms-weekmask-prior/scenario.json) | Run COUNTIF after the second WEEKNUM. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-proof](ms-weekmask-proof/scenario.json) | Force full calculation and rebuild before removing the day shift. | 3 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-rangebad](ms-weekmask-rangebad/scenario.json) | Repeat the same edits with a two-cell holiday range. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-reader](ms-weekmask-reader/scenario.json) | Move the date across a week boundary, into March and then into the next year. | 8 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-rectcount](ms-weekmask-rectcount/scenario.json) | Use COUNTIFS with one condition on a two-column rectangle. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-ref](ms-weekmask-ref/scenario.json) | Pass C1 as the holiday. Edit the serial and replace it with two kinds of invalid input. | 9 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-reorder](ms-weekmask-reorder/scenario.json) | Calculate WORKDAY before the valid week number. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-same](ms-weekmask-same/scenario.json) | Repeat an identical criterion on the same column in COUNTIFS. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-separate](ms-weekmask-separate/scenario.json) | Read an ordinary cell holding the same WORKDAY result. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-several](ms-weekmask-several/scenario.json) | Give COUNTIFS a second condition. | 14 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-shapeshift](ms-weekmask-shapeshift/scenario.json) | Change the width and height of the counted rectangle independently with INDEX. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-shrink](ms-weekmask-shrink/scenario.json) | Change the number of holidays selected by TAKE from one to zero. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-simple](ms-weekmask-simple/scenario.json) | Sum the input directly. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-sort](ms-weekmask-sort/scenario.json) | Sort the two inputs before adding them. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-stack](ms-weekmask-stack/scenario.json) | Wrap the input to SUM in VSTACK. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-startlate](ms-weekmask-startlate/scenario.json) | Calculate WORKDAY after both week numbers. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-stringlen](ms-weekmask-stringlen/scenario.json) | Take the length of the TEXT result first. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-subtotal](ms-weekmask-subtotal/scenario.json) | Hide, hide again and show a row with SUBTOTAL 109 in the calculation. | 10 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-sum](ms-weekmask-sum/scenario.json) | Use SUM with the same visibility commands. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-sunday](ms-weekmask-sunday/scenario.json) | Start with return type 1 and repeat the same dates. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-switch](ms-weekmask-switch/scenario.json) | Switch between SUBTOTAL and SUM without changing the values. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-textnum](ms-weekmask-textnum/scenario.json) | Read the same strings with VALUE. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-totals](ms-weekmask-totals/scenario.json) | Use SUMIF with the same criterion edits. | 14 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-tree](ms-weekmask-tree/scenario.json) | Apply and remove a filter beside a SUBTOTAL before changing the initial week start. | 8 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-uselet](ms-weekmask-uselet/scenario.json) | Assign the week number and the shifted date to successive LET variables. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-val](ms-weekmask-val/scenario.json) | Add zero to C1 before passing it as the holiday. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-valueif](ms-weekmask-valueif/scenario.json) | Switch between the string 1 and the number 1 without changing the zero product. | 2 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-valueop](ms-weekmask-valueop/scenario.json) | Use VALUE on the changing input. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-weekwalk](ms-weekmask-weekwalk/scenario.json) | Advance the date one day at a time starting on 1 January 2023. | 16 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-wknul](ms-weekmask-wknul/scenario.json) | Keep the shift at zero while changing the weekend code and passing holidays. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-wknuml](ms-weekmask-wknuml/scenario.json) | Change the weekend code with a nonzero shift and the same holidays. | 6 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-workintl](ms-weekmask-workintl/scenario.json) | Supply an explicit weekend code when shifting the date. | 4 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-wrapped](ms-weekmask-wrapped/scenario.json) | Sum the cell before multiplying by zero. | 0 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-xnpvalue](ms-weekmask-xnpvalue/scenario.json) | Change the first date of an XNPV calculation. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-yearerror](ms-weekmask-yearerror/scenario.json) | Hold basis 2 and change the end date to a negative serial and then an error. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-yearfrac](ms-weekmask-yearfrac/scenario.json) | Change the YEARFRAC basis, including an invalid code. | 5 | 0 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekmask-zero](ms-weekmask-zero/scenario.json) | Start with no shift. Try positive and negative fractions and whole days. | 3 | 0 |

### When the last match lies past the result range

**Excel and DNA Calc can read the same cell and disagree about when to read it again.** [Microsoft](https://support.microsoft.com/en-us/excel/functions/lookup-function) specifies equally sized vectors for LOOKUP. These tests deliberately shorten the result reference. [DNA Calc's implementation](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) describes reading beyond the end and recording the extra cell as an input. We changed that cell after the initial lookup.

- [Minimum](ms-lastrows-minimum/scenario.json) starts with only B3 and F1 populated. Both give 30 for `=LOOKUP(3,{1;2;3},B1:B2)`. Set B3 to 33. Excel keeps 30 and DNA Calc returns 33. Full calculation restores agreement.
- [Use a range](ms-lastrows-plain/scenario.json) of three keys and both update immediately. [Add just a unary plus](ms-lastrows-unary/scenario.json) so the keys are `+A1:A3` and the 30 versus 33 difference returns. [SEQUENCE inside LOOKUP](ms-lastrows-sequence/scenario.json) also differs. [Refer to the spilled sequence](ms-lastrows-lookupspill/scenario.json) and the results match. [Include B3 explicitly](ms-lastrows-resultequal/scenario.json) and both update. [Add zero to the short result range](ms-lastrows-resultarray/scenario.json) and both give `#N/A` from the outset.
- [A single cell](ms-lastrows-across/scenario.json) as the result reference makes position two read to the right. Changing C1 to 33 leaves 30 in Excel versus 33 in DNA Calc. [A vertical two-cell key reference](ms-lastrows-acrossref/scenario.json) again restores agreement.
- [Touch a different key](ms-lastrows-change/scenario.json) after the missed edit. Changing A1 to zero leaves the selected position alone but brings Excel to 33. The next edit leaves 33 versus 39. [A formula in B3](ms-lastrows-computed/scenario.json) can recalculate to 33 while the Excel lookup stays at 30. [Starting with an error](ms-lastrows-error/scenario.json) leaves Excel at `#N/A` versus 33. After refreshing the lookup and restoring the error, the results reverse. Editing B1, inside the declared range, restores agreement.

**Which calculation refreshes the result?**

- In [automatic mode](ms-lastrows-fullpass/scenario.json), application, worksheet and range calculation leave 30 versus 33. Full calculation at step 5 catches up. Another edit gives 33 versus 39 until rebuild.
- In [manual mode](ms-lastrows-manualarray/scenario.json), the difference first appears on application calculation at step 3. Calculating the dependent F2 alone at step 5 leaves 31 versus 34. Calculating F1 at step 6 gives 33 in both while F2 still differs. Calculating F2 again restores 34 in both. [Direct keys](ms-lastrows-manualref/scenario.json) agree at every step.

**Following the last matching record**

[Dave Bruns](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) uses LOOKUP with a reciprocal test to find the last nonempty cell. We tested the last `x` with `=LOOKUP(2,1/(A1:A3="x"),B1:B2)`. Our shorter result reference is intentional.

- [Last match](ms-lastrows-last/scenario.json) moves from row 3 to row 2 and back. The first B3 edit gives 30 versus 33. Both return 20 when A3 stops matching and pick up 37 when it matches again. Editing B3 to 39 leaves 37 versus 39. Writing the same `x` to A1 restores agreement. [Using B1:B3](ms-lastrows-lastfull/scenario.json) throughout also gives matching readings.
- [An indirect dependency](ms-lastrows-chain/scenario.json) through B1 initially keeps the lookup current even though the answer comes from B3. Replace B1's formula with a constant, change B3 and get 33 versus 40. [Add `0*B3`](ms-lastrows-support/scenario.json) and both stay current. [Use C3 instead](ms-lastrows-neighbour/scenario.json) and the first edit again gives 30 versus 33.
- [Clear B3](ms-lastrows-clear/scenario.json) and Excel keeps 30 versus zero. After touching B1, entering 38 gives zero versus 38. [Copying](ms-lastrows-copy/scenario.json) or [entering a formula](ms-lastrows-entry/scenario.json) also leaves 30 versus 33 at step 1. [Moving the results to another sheet](ms-lastrows-other/scenario.json) leaves the difference through calculation of both sheets. [Naming the lookup](ms-lastrows-alias/scenario.json) still gives 30 versus 33. [Ask for two results](ms-lastrows-lift/scenario.json) and the spill sum gives 60 versus 66.
- [Change the endpoint](ms-lastrows-narrow/scenario.json) in `B1:INDEX(B1:B2,E1)` from two cells to one. The third result now comes from D1. Changing D1 gives 96 versus 99. Restore two cells, change B3 and get 33 versus 37. [Give INDEX all three cells](ms-lastrows-vary/scenario.json) and the initial two-cell selection updates immediately. [Use a spill for the result range](ms-lastrows-anchor/scenario.json) and the initial edit gives 30 versus 33. An attempted expansion into B3 blocks the spill. Shrinking it restores agreement until the next B3 edit.

**Change the type of a lookup argument without changing its numbers**

- [IF](ms-lastrows-ifkey/scenario.json) switches between `A1:A3` and `A1:A3+0`. ISREF goes from true to false and back. Only the middle B3 edit is missed, giving 33 versus 36. [Reverse the branches](ms-lastrows-ifrev/scenario.json) and the first and last edits are missed. [Redefine the key name](ms-lastrows-namekey/scenario.json) and the middle edit is missed again. [In manual mode](ms-lastrows-toggle/scenario.json) application calculation gives 33 versus 36 at step 7 and calculating F1 brings both to 36.
- [Switch the result reference](ms-lastrows-switchret/scenario.json) instead. When B1:B3 appears in the other branch of IF, even the edits with B1:B2 selected agree. [Select a fourth result](ms-lastrows-twoextra/scenario.json) and the missed update moves to B4. [Cut B3 to B4](ms-lastrows-movekey/scenario.json) and the result is 30 versus zero, then 30 versus 39 after entering a new value in B3.
- [Ask for positions 2 and 3 together](ms-lastrows-refpair/scenario.json). Even with plain range keys, the second spill cell gives 30 versus 33. The anchor stays at 20 and the sum gives 50 versus 53.

**When does a row operation catch up?**

[Charles Williams](https://decisionmodels.com/calcsecretsi.htm) discusses filtering, changes to row visibility and structural edits as calculation triggers. We used the stale lookup in F1 as a probe. The filter is on D, separate from the keys and amounts. J1 reads B3 directly.

- [Hide the already hidden row](ms-lastrows-rehide/scenario.json) after each edit. Excel catches up to 33 at step 3 and 37 at step 6. [Show it twice](ms-lastrows-unhide/scenario.json) and only the first request catches up. [Start visible](ms-lastrows-showing/scenario.json) and neither Show catches up. [Hide the second key](ms-lastrows-keyhide/scenario.json) and both Hide requests work even though the third key still wins. [Hide row 50](ms-lastrows-farhide/scenario.json) or [use literal keys](ms-lastrows-otherref/scenario.json) and Excel keeps 30.
- [In manual mode](ms-lastrows-hideoff/scenario.json) both return 33 after Hide and application calculation. Edit the hidden amount again. Sheet calculation gives 33 versus 37 at step 6. Application calculation and switching to automatic leave the difference in place.
- [Reapply an all-pass filter](ms-lastrows-again/scenario.json) and both edits reach F1. [Set AutoFilterMode to false twice](ms-lastrows-remove/scenario.json) and only the first edit reaches F1 in Excel. [Filter below the records](ms-lastrows-farfilter/scenario.json) or [sort D descending](ms-lastrows-reverse/scenario.json) and Excel stays at 30. [Insert a row below the data](ms-lastrows-farshift/scenario.json) and Excel catches up each time.

**A dependent can lag even when the formula never selects itself**

[Microsoft](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) describes enabling iterative calculation for circular references. Here the iteration limit, the selector and even the position of the reader matter.

- [Four cells](ms-lastrows-quiet/scenario.json) isolate the effect. B1 starts at 10, C1 stays at 1, B2 contains `=INDEX(B1:B2,C1)+1` and D1 reads B2. Allow one iteration. Set B1 to 20 and then 30. Both engines calculate 21 and 31 in B2. D1 shows 21 then 31 in Excel, 11 then 21 in DNA Calc. Application calculation brings both to 31. [IF](ms-lastrows-quietif/scenario.json) behaves similarly. [Two iterations](ms-lastrows-twice/scenario.json), [iteration off](ms-lastrows-norun/scenario.json) and [excluding B2 from INDEX](ms-lastrows-shorter/scenario.json) all give agreement throughout.
- [Select B2 and switch back](ms-lastrows-exit/scenario.json). At step 1 B2 is 12 and D1 is 11 in both. At step 2 B2 returns to 11. D1 gives 11 versus 12. [Calculate twice after leaving](ms-lastrows-exitapp/scenario.json) and the next source edit still produces a lag. [Use manual mode](ms-lastrows-exitslow/scenario.json) and the difference appears on application calculation at step 6. [Calculate the sheet](ms-lastrows-exitsheet/scenario.json) and D1 gives 11 versus 13 until D1 itself is calculated.
- [IF with both branches exercised](ms-lastrows-exitif/scenario.json) differs on exit. [Move the reader below B2](ms-lastrows-exitrow/scenario.json), [use OFFSET](ms-lastrows-exitoffset/scenario.json) or [allow five iterations](ms-lastrows-exitmany/scenario.json) and all readings match.
- [LOOKUP with B3 included](ms-lastrows-selffull/scenario.json) and [XLOOKUP](ms-lastrows-x/scenario.json) both give 210 versus 260 in F1 at step 6, then 260 versus 210 after editing B2. Reentering the cycle restores agreement. [Stop the LOOKUP result range at B2](ms-lastrows-selfref/scenario.json) and both engines still iterate through B3 but now agree on F1 throughout.

**When the last qualifying row disappears**

[Tutorials Center](https://tutorialscenter.com/excel/dynamic-and-interactive-charts) describes chart ranges sized from another column and rolling windows. We measured the formulas that would feed a chart. The driver does not observe the chart. Microsoft documents the empty results of [FILTER](https://support.microsoft.com/en-us/excel/functions/filter-function) and [TAKE](https://support.microsoft.com/en-us/excel/functions/take-function). The following comparisons test how reference operators handle those results.

- [Keep the last two records](ms-lastrows-take/scenario.json) in a name. Clear the final three keys at step 8. Summing the name gives `#CALC!` in both engines. Summing the range between its first and last INDEX results gives `#VALUE!` in Excel versus `#CALC!` in DNA Calc. Restoring a key at step 10 restores agreement.
- [Switch from a range to an empty FILTER](ms-lastrows-empty/scenario.json) at step 3. INDEX alone and ROW of that INDEX both give `#CALC!`. Range, intersection and union give `#VALUE!` versus `#CALC!`. [Supply NA()](ms-lastrows-replace/scenario.json) and the error agrees. [A one-cell FILTER](ms-lastrows-shortest/scenario.json) suffices for the difference with `SUM(B1:TipHere)`. [An explicit NA() fallback](ms-lastrows-missing/scenario.json) again restores agreement.
- [Take zero rows](ms-lastrows-taken/scenario.json) and ERROR.TYPE of the range sum gives 3 versus 14. Restoring the row count at step 3 restores agreement. [Calculate F1:F5 in manual mode](ms-lastrows-manual/scenario.json) for the same difference at step 3 or [change the name definition](ms-lastrows-nameedit/scenario.json) to see it at step 2.
- [Use XLOOKUP as the endpoint](ms-lastrows-directlookup/scenario.json) without any name. Removing the first match gives 30 in both. Removing the second invokes the empty FILTER and gives `#VALUE!` versus `#CALC!`. Both recover at step 4. [Inline INDEX](ms-lastrows-directindex/scenario.json) and [inline OFFSET](ms-lastrows-directoffset/scenario.json) also differ.
- [Put division by zero second](ms-lastrows-div/scenario.json) and all three reference operators give `#VALUE!` versus `#CALC!` for the zero-row first operand. Put division first and both return `#DIV/0!`. [Reference the cell containing the error](ms-lastrows-staged/scenario.json) and both agree. [Add zero](ms-lastrows-valued/scenario.json) and both operand orders differ.
- [Block a spill](ms-lastrows-spill/scenario.json) with the same addition of zero at the anchor and the comparison becomes `#VALUE!` versus `#SPILL!` (3 versus 9). [Use the spill reference](ms-lastrows-blocked/scenario.json) and the errors agree. [A nested array in MAP](ms-lastrows-nested/scenario.json) produces the 3 versus 14 difference. [An uncalled LAMBDA](ms-lastrows-lambda/scenario.json) agrees.

**Does a defined name still refer to cells?**

[Microsoft](https://support.microsoft.com/en-us/excel/functions/iferror-function) describes the fallback value of IFERROR. We compared using the same expression inline and in a defined name.

- [TipHere](ms-lastrows-once/scenario.json) uses `IFERROR(FILTER(B1,A1),B2)` with absolute sheet references. Set A1 to zero. Both engines sum the name to 20. In Excel, ISREF is true for the name and false inline. In DNA Calc both are false. Excel gives 30 for `SUM(B1:TipHere)`, 20 for SUBTOTAL and `$B$2` for CELL. DNA Calc gives `#VALUE!` for both totals and the fallback text for CELL. [Calculate only the readers](ms-lastrows-count/scenario.json) in manual mode and the difference first appears at step 3. [IFNA](ms-lastrows-na/scenario.json) also differs.
- [Start with B2 blank](ms-lastrows-blank/scenario.json) and COUNT returns zero versus one. [Use B2:B3](ms-lastrows-area/scenario.json) and SUBTOTAL gives 50 versus `#SPILL!`. Editing B2 changes Excel's result to 55. [Add zero to B2](ms-lastrows-plus/scenario.json), [use FILTER's own fallback](ms-lastrows-built/scenario.json) or [catch a single error in a larger array](ms-lastrows-array/scenario.json) and the readings agree.
- [INDEX with a scalar row](ms-lastrows-scalar/scenario.json) agrees for 1, 2, 3, 0 and −1. [Pass the row through FILTER](ms-lastrows-arrayrow/scenario.json). At open the named endpoint gives 10 versus `#VALUE!`, while the inline endpoint gives `#VALUE!` in both. The named endpoint gives `#REF!` versus `#VALUE!` for row 3. For row zero, summing the name alone gives 30 versus 10.
- [Return two row numbers](ms-lastrows-filtertwo/scenario.json) at step 1. Summing the name alone gives 10 versus 30 while summing the inline INDEX gives 30 in both. [Extract the first row number with INDEX](ms-lastrows-reuse/scenario.json) and only the empty FILTER differs. [Use TAKE on one cell](ms-lastrows-tiny/scenario.json) and all steps agree.

**The same OFFSET name read from different rows**

- [Use A1:A2 as offsets](ms-lastrows-location/scenario.json) for a two-row range starting at B1. With offsets 0 and 1, three identical sums of the name in F1:F3 give 30, 60 and `#VALUE!` in Excel. DNA Calc gives 30 in every row. The range sums in D1:D3 give 30, 70 and `#VALUE!` versus three errors. [Move the offsets down one row](ms-lastrows-aligned/scenario.json) and the Excel results move with them. [Write the intersection explicitly with @](ms-lastrows-force/scenario.json) and both engines follow the row. [Supply the offsets through FILTER](ms-lastrows-expand/scenario.json) and Excel's three range sums move together while DNA Calc gives `#VALUE!`.
- [Use the literal offsets 0 and 1](ms-lastrows-hidemask/scenario.json). Both engines sum the name to 30. Both give 90, 50, 10, 50 and 90 for the sum of SUBTOTAL results as rows 2 and 3 are hidden and shown. In Excel the sums of `B1:PartsHere`, `PartsHere B2:B3` and `(PartsHere,B4)` are 30, 20 and 110. DNA Calc gives `#VALUE!` for all three. The inline OFFSET endpoint gives `#VALUE!` in both.
- [Reverse the offsets](ms-lastrows-flip/scenario.json) and Excel's three sums become 70, 60 and 140. [Select individual cells](ms-lastrows-single/scenario.json) and the empty intersection gives `#NULL!` versus `#VALUE!`. [Switch to the offsets with IF](ms-lastrows-arrayof/scenario.json) and both operand orders differ. [Use INDIRECT](ms-lastrows-indirect/scenario.json) and the same operators still differ. [One offset](ms-lastrows-one/scenario.json) and [INDEX around OFFSET](ms-lastrows-index/scenario.json) give agreement throughout.

Of these 107 workbooks, 77 differed and 30 matched throughout. Five spill cell readings differed. No operation was refused. The counts include repeated observations of the same behaviour.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-lastrows-across --case ms-lastrows-acrossref --case ms-lastrows-again --case ms-lastrows-alias --case ms-lastrows-aligned --case ms-lastrows-anchor --case ms-lastrows-area --case ms-lastrows-array --case ms-lastrows-arrayof --case ms-lastrows-arrayrow --case ms-lastrows-blank --case ms-lastrows-blocked --case ms-lastrows-built --case ms-lastrows-chain --case ms-lastrows-change --case ms-lastrows-clear --case ms-lastrows-computed --case ms-lastrows-copy --case ms-lastrows-count --case ms-lastrows-directindex --case ms-lastrows-directlookup --case ms-lastrows-directoffset --case ms-lastrows-div --case ms-lastrows-empty --case ms-lastrows-entry --case ms-lastrows-error --case ms-lastrows-exit --case ms-lastrows-exitapp --case ms-lastrows-exitif --case ms-lastrows-exitmany --case ms-lastrows-exitoffset --case ms-lastrows-exitrow --case ms-lastrows-exitsheet --case ms-lastrows-exitslow --case ms-lastrows-expand --case ms-lastrows-farfilter --case ms-lastrows-farhide --case ms-lastrows-farshift --case ms-lastrows-filtertwo --case ms-lastrows-flip --case ms-lastrows-force --case ms-lastrows-fullpass --case ms-lastrows-hidemask --case ms-lastrows-hideoff --case ms-lastrows-ifkey --case ms-lastrows-ifrev --case ms-lastrows-index --case ms-lastrows-indirect --case ms-lastrows-keyhide --case ms-lastrows-lambda --case ms-lastrows-last --case ms-lastrows-lastfull --case ms-lastrows-lift --case ms-lastrows-location --case ms-lastrows-lookupspill --case ms-lastrows-manual --case ms-lastrows-manualarray --case ms-lastrows-manualref --case ms-lastrows-minimum --case ms-lastrows-missing --case ms-lastrows-movekey --case ms-lastrows-na --case ms-lastrows-nameedit --case ms-lastrows-namekey --case ms-lastrows-narrow --case ms-lastrows-neighbour --case ms-lastrows-nested --case ms-lastrows-norun --case ms-lastrows-once --case ms-lastrows-one --case ms-lastrows-other --case ms-lastrows-otherref --case ms-lastrows-plain --case ms-lastrows-plus --case ms-lastrows-quiet --case ms-lastrows-quietif --case ms-lastrows-refpair --case ms-lastrows-rehide --case ms-lastrows-remove --case ms-lastrows-replace --case ms-lastrows-resultarray --case ms-lastrows-resultequal --case ms-lastrows-reuse --case ms-lastrows-reverse --case ms-lastrows-scalar --case ms-lastrows-selffull --case ms-lastrows-selfref --case ms-lastrows-sequence --case ms-lastrows-shorter --case ms-lastrows-shortest --case ms-lastrows-showing --case ms-lastrows-single --case ms-lastrows-spill --case ms-lastrows-staged --case ms-lastrows-support --case ms-lastrows-switchret --case ms-lastrows-take --case ms-lastrows-taken --case ms-lastrows-tiny --case ms-lastrows-toggle --case ms-lastrows-twice --case ms-lastrows-twoextra --case ms-lastrows-unary --case ms-lastrows-unhide --case ms-lastrows-valued --case ms-lastrows-vary --case ms-lastrows-x --out target/lastrows
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 107 workbooks and 844 states. Of 4,061 formula readings, 3,350 matched and 711 differed. A fresh Excel session reproduced all 844 states in 107 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-across](ms-lastrows-across/scenario.json) | Ask for item two with only a single cell supplied for the result. Edit its neighbour on the right. | 4 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-acrossref](ms-lastrows-acrossref/scenario.json) | Replace the two literal keys with a two-cell reference and repeat the horizontal result edit. | 0 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-again](ms-lastrows-again/scenario.json) | Reapply a filter that admits every record after each edit. | 4 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-alias](ms-lastrows-alias/scenario.json) | Define the whole last-match lookup as a workbook name and use it in F1. | 6 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-aligned](ms-lastrows-aligned/scenario.json) | Move the offset inputs down a row, leaving the three readers in place. | 24 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-anchor](ms-lastrows-anchor/scenario.json) | Use a two-row spill as the result vector. Block its expansion, then shrink it and change the third result again. | 4 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-area](ms-lastrows-area/scenario.json) | Use a two-cell fallback and observe SUBTOTAL, ROW and CELL as well as the endpoint. | 15 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-array](ms-lastrows-array/scenario.json) | Catch just one error in a two-element array. | 0 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-arrayof](ms-lastrows-arrayof/scenario.json) | Switch from a cell to two overlapping references. Test both operand orders. | 14 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-arrayrow](ms-lastrows-arrayrow/scenario.json) | Pass the row through a single-cell FILTER, testing absent, valid, zero and invalid positions. | 36 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-blank](ms-lastrows-blank/scenario.json) | Leave the fallback cell blank, count it, then populate it. | 16 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-blocked](ms-lastrows-blocked/scenario.json) | Use a spill reference to the same anchor and repeat the obstruction. | 0 | 0 |
| [Microsoft / FILTER function](https://support.microsoft.com/en-us/excel/functions/filter-function) | [ms-lastrows-built](ms-lastrows-built/scenario.json) | Pass B2 as the fallback argument of FILTER itself. | 0 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-chain](ms-lastrows-chain/scenario.json) | Let an unselected result depend on B3, then replace that formula with a constant and edit B3 again. | 4 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-change](ms-lastrows-change/scenario.json) | Change a key that leaves the selection alone. Then move the selection into the result reference and back. | 4 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-clear](ms-lastrows-clear/scenario.json) | Clear the selected cell, edit inside the stated result range and fill the cleared cell again. | 6 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-computed](ms-lastrows-computed/scenario.json) | Recalculate a formula supplying the third result and then edit a declared result cell. | 8 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-copy](ms-lastrows-copy/scenario.json) | Copy a new value to the cell just outside the result range. | 4 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-count](ms-lastrows-count/scenario.json) | Calculate only F1:F9 after switching to the reference fallback in manual mode. | 20 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-directindex](ms-lastrows-directindex/scenario.json) | Use FILTER in the row argument of INDEX without referring to a name. | 4 | 0 |
| [Microsoft / XLOOKUP function](https://support.microsoft.com/en-us/excel/functions/xlookup-function) | [ms-lastrows-directlookup](ms-lastrows-directlookup/scenario.json) | Move an XLOOKUP result from the first row to the second. Remove the final match so its FILTER fallback is empty. | 4 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-directoffset](ms-lastrows-directoffset/scenario.json) | Use FILTER as the row offset in an inline OFFSET endpoint. | 4 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-div](ms-lastrows-div/scenario.json) | Pair zero-row TAKE with division by zero in both operand orders. | 8 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-empty](ms-lastrows-empty/scenario.json) | Use IF to switch from an ordinary two-cell range to a FILTER with no records. Switch back after calculation. | 18 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-entry](ms-lastrows-entry/scenario.json) | Write a formula over the selected value and then change the formula. | 6 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-error](ms-lastrows-error/scenario.json) | Replace an error with a number, then restore the error. Touch the declared range after each change. | 6 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exit](ms-lastrows-exit/scenario.json) | Let INDEX select its own cell for one step, switch back and edit the other choice. | 2 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitapp](ms-lastrows-exitapp/scenario.json) | Calculate twice after leaving the cycle and then edit the selected precedent. | 2 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitif](ms-lastrows-exitif/scenario.json) | Select the same two cells with IF. | 2 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitmany](ms-lastrows-exitmany/scenario.json) | Allow five iterations per calculation. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitoffset](ms-lastrows-exitoffset/scenario.json) | Replace INDEX with OFFSET and repeat the same transitions. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitrow](ms-lastrows-exitrow/scenario.json) | Place the dependent below the formula in B3. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitsheet](ms-lastrows-exitsheet/scenario.json) | Calculate the sheet on exit, then just the dependent. | 1 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-exitslow](ms-lastrows-exitslow/scenario.json) | Use application calculation in manual mode to enter and leave the cycle. | 3 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-expand](ms-lastrows-expand/scenario.json) | Pass the same offsets through FILTER before calling OFFSET. | 21 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-farfilter](ms-lastrows-farfilter/scenario.json) | Filter below the lookup and its results. | 12 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-farhide](ms-lastrows-farhide/scenario.json) | Hide a row well below all the inputs. | 12 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-farshift](ms-lastrows-farshift/scenario.json) | Insert rows well below the inputs. | 4 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-filtertwo](ms-lastrows-filtertwo/scenario.json) | Let FILTER supply one, two or no row numbers. Sum the name and the inline expression separately. | 35 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-flip](ms-lastrows-flip/scenario.json) | Reverse the array of offsets in place, then edit each referenced amount. | 28 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-force](ms-lastrows-force/scenario.json) | Apply explicit intersection to the offset range in the name. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-fullpass](ms-lastrows-fullpass/scenario.json) | Compare application, worksheet, range, full and rebuild calculations after an edit outside the result reference. | 10 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-hidemask](ms-lastrows-hidemask/scenario.json) | Pass two vertical offsets, then hide and show rows in the overlap. | 28 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-hideoff](ms-lastrows-hideoff/scenario.json) | Hide in manual mode before calculating, then edit the hidden row again. | 6 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-ifkey](ms-lastrows-ifkey/scenario.json) | Switch the keys from a range to its values and back while editing the same extra result. | 2 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-ifrev](ms-lastrows-ifrev/scenario.json) | Start with calculated keys and briefly switch to the range. | 4 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-index](ms-lastrows-index/scenario.json) | Use INDEX around the OFFSET result. | 0 | 0 |
| [Microsoft / Reference operators](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-lastrows-indirect](ms-lastrows-indirect/scenario.json) | Return the same two overlapping references with INDIRECT. | 24 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-keyhide](ms-lastrows-keyhide/scenario.json) | Hide the second key while the third key still wins. | 4 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-lambda](ms-lastrows-lambda/scenario.json) | Return an uncalled LAMBDA instead of a cell reference. | 0 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-last](ms-lastrows-last/scenario.json) | Move the final match from row 3 to row 2 and back. Repeat an unchanged key after editing the third result. | 4 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-lastfull](ms-lastrows-lastfull/scenario.json) | Include the entire result vector before moving the last match. | 0 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-lift](ms-lastrows-lift/scenario.json) | Ask for two results from the same mask and sum the spill. | 6 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-location](ms-lastrows-location/scenario.json) | Read the same name from three rows, with offsets in the first two. | 31 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-lookupspill](ms-lastrows-lookupspill/scenario.json) | Supply the three keys as a reference to a spilled SEQUENCE. | 0 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-lastrows-manual](ms-lastrows-manual/scenario.json) | Set the length to zero in manual mode and calculate the endpoint readers only. | 6 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-manualarray](ms-lastrows-manualarray/scenario.json) | In manual mode refresh the dependent alone, then the lookup, then the dependent again. | 7 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-manualref](ms-lastrows-manualref/scenario.json) | Change only the lookup vector to a direct range in the manual calculation experiment. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-minimum](ms-lastrows-minimum/scenario.json) | Change the third value read through a two-cell result reference. The lookup keys are a three-element array constant. | 1 | 0 |
| [Microsoft / FILTER function](https://support.microsoft.com/en-us/excel/functions/filter-function) | [ms-lastrows-missing](ms-lastrows-missing/scenario.json) | Give the single-cell FILTER an explicit error fallback. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-movekey](ms-lastrows-movekey/scenario.json) | Cut the extra result to a new address and repopulate the original. | 8 | 0 |
| [Microsoft / Reference operators](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-lastrows-na](ms-lastrows-na/scenario.json) | Use IFNA with a missing value and the same reference fallback. | 15 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-lastrows-nameedit](ms-lastrows-nameedit/scenario.json) | Redefine an existing name as a zero-row TAKE, calculate and change the definition back. | 4 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-namekey](ms-lastrows-namekey/scenario.json) | Change the definition of the key name in place and then restore it. | 2 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-narrow](ms-lastrows-narrow/scenario.json) | Change the end of the result range with INDEX. Shrink to one cell and change the value selected to its right. | 6 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-neighbour](ms-lastrows-neighbour/scenario.json) | Change the extra zero term to reference the adjacent cell instead. | 6 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-nested](ms-lastrows-nested/scenario.json) | Switch from a cell reference to a MAP whose callback returns multiple values. | 14 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-norun](ms-lastrows-norun/scenario.json) | Use the same selector with iteration disabled. | 0 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-once](ms-lastrows-once/scenario.json) | Remove the only matching row so IFERROR selects B2. Compare a defined name with the inline expression. | 15 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-one](ms-lastrows-one/scenario.json) | Use a single offset and observe the name beside its inline definition. | 0 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-other](ms-lastrows-other/scenario.json) | Put the results on another sheet. Calculate both sheets before changing a declared result. | 8 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-otherref](ms-lastrows-otherref/scenario.json) | Repeat Hide with a literal key array and the same result cells. | 12 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-plain](ms-lastrows-plain/scenario.json) | Supply the three keys as a range. Edit the selected cell outside the result reference, then an unselected cell inside it. | 0 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-lastrows-plus](ms-lastrows-plus/scenario.json) | Change B2 to B2+0 in the fallback. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-quiet](ms-lastrows-quiet/scenario.json) | Allow one iteration. Edit the selected source twice without ever selecting the formula itself. | 2 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-quietif](ms-lastrows-quietif/scenario.json) | Keep IF on the noncircular branch while its source changes. | 2 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-refpair](ms-lastrows-refpair/scenario.json) | Ask for two positions using a plain key range. Inspect both spill cells and their sum. | 4 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-rehide](ms-lastrows-rehide/scenario.json) | Hide row 3 again after each missed update. | 4 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-remove](ms-lastrows-remove/scenario.json) | Remove the filter twice, editing the result before each removal. | 8 | 0 |
| [Microsoft / FILTER function](https://support.microsoft.com/en-us/excel/functions/filter-function) | [ms-lastrows-replace](ms-lastrows-replace/scenario.json) | Provide NA() explicitly for the empty result and repeat the endpoint tests. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-resultarray](ms-lastrows-resultarray/scenario.json) | Add zero to the short result range too. Check whether the third result is still read. | 0 | 0 |
| [Microsoft / LOOKUP function](https://support.microsoft.com/en-us/excel/functions/lookup-function) | [ms-lastrows-resultequal](ms-lastrows-resultequal/scenario.json) | Use the entire result range alongside computed keys. | 0 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-reuse](ms-lastrows-reuse/scenario.json) | Take the first FILTER result through another INDEX before selecting a row. | 4 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-reverse](ms-lastrows-reverse/scenario.json) | Sort the neighbouring records into descending order. | 12 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-scalar](ms-lastrows-scalar/scenario.json) | Supply the row to INDEX as a scalar and compare the name with its inline definition. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-selffull](ms-lastrows-selffull/scenario.json) | Select the current formula in the result vector, then return to the prior row. Inspect the dependent after leaving the cycle. | 2 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-selfref](ms-lastrows-selfref/scenario.json) | Shorten the result vector by one row so the same self-reference falls outside it. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-sequence](ms-lastrows-sequence/scenario.json) | Supply SEQUENCE directly as the lookup vector. | 6 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-shorter](ms-lastrows-shorter/scenario.json) | Exclude the formula cell from the INDEX range without changing the row number. | 0 | 0 |
| [Microsoft / FILTER function](https://support.microsoft.com/en-us/excel/functions/filter-function) | [ms-lastrows-shortest](ms-lastrows-shortest/scenario.json) | Use a named one-cell FILTER as the upper end of a sum. Remove the match. | 3 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-showing](ms-lastrows-showing/scenario.json) | Show row 3 when it starts visible. | 12 | 0 |
| [Microsoft / OFFSET function](https://support.microsoft.com/en-us/excel/functions/offset-function) | [ms-lastrows-single](ms-lastrows-single/scenario.json) | Select one cell at each offset so the first intersection is empty. | 24 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-spill](ms-lastrows-spill/scenario.json) | Use the value of a spill anchor plus zero as an endpoint. Introduce and clear an obstruction. | 14 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-staged](ms-lastrows-staged/scenario.json) | Use a direct reference to the cell displaying an empty FILTER result. | 0 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-support](ms-lastrows-support/scenario.json) | Mention the selected cell directly through a term that always contributes zero. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-switchret](ms-lastrows-switchret/scenario.json) | Keep the long result range in an unselected IF branch. | 0 | 0 |
| [Tutorials Center / Dynamic chart ranges and rolling windows](https://tutorialscenter.com/excel/dynamic-and-interactive-charts) | [ms-lastrows-take](ms-lastrows-take/scenario.json) | Use TAKE and FILTER for the last two records. Clear the final qualifying rows, inspect the name both alone and between two INDEX endpoints, then restore one match. | 2 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-lastrows-taken](ms-lastrows-taken/scenario.json) | Use a named TAKE result as the upper endpoint. Reduce the length to zero and then restore it. | 4 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-lastrows-tiny](ms-lastrows-tiny/scenario.json) | Pass the row through TAKE of a single cell. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-toggle](ms-lastrows-toggle/scenario.json) | Switch the keys in manual mode. Calculate the sheet's lookup on its own after a missed edit. | 4 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-twice](ms-lastrows-twice/scenario.json) | Allow two iterations and repeat the same edits. | 0 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-twoextra](ms-lastrows-twoextra/scenario.json) | Alternate between two results beyond the declared end, editing each in turn. | 10 | 0 |
| [DNA Calc / Reading past the end of a LOOKUP result vector](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1946-L1972) | [ms-lastrows-unary](ms-lastrows-unary/scenario.json) | Apply unary plus to the same key range without changing its values. | 6 | 0 |
| [Charles Williams / Volatile actions](https://decisionmodels.com/calcsecretsi.htm) | [ms-lastrows-unhide](ms-lastrows-unhide/scenario.json) | Show row 3 twice with an edit before each request. | 8 | 0 |
| [Microsoft / Causes of calculation errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-lastrows-valued](ms-lastrows-valued/scenario.json) | Add zero to the same reference and repeat each operator in both orders. | 14 | 0 |
| [Dave Bruns / Get value of last non-empty cell](https://exceljet.net/formulas/get-value-of-last-non-empty-cell) | [ms-lastrows-vary](ms-lastrows-vary/scenario.json) | Let INDEX see a wider input even when the endpoint still selects just two cells. | 0 | 0 |
| [Microsoft / Iterative calculation](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-lastrows-x](ms-lastrows-x/scenario.json) | Switch XLOOKUP away from its own cell, edit the result and return to the cycle. | 2 | 0 |

### Sorting on results that move with the rows

**Both applications can agree on the first sort and put the rows in opposite orders on the second.** Two small examples use a running value and the second cell of a spilled array. Column A records the order even when dependent formulas have yet to recalculate.

[Microsoft](https://support.microsoft.com/en-gb/excel/sort-data-in-a-range-or-table-in-excel) warns that recalculating sorted formulas can change their values. [Charles Williams](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) describes turning a circular reference on and off with IF. We used that switch to give the calculation a known starting value. These tests use [Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) and record each intermediate state.

**Moving a circular formula in automatic mode**

- [Move](ms-sortkeys-move/scenario.json) starts with 2 and 1 in A1:A2, `=B1+1` in B1 and zero in B2. With one iteration per calculation the opening reading is 5 in both. Sort ascending on A. Both move the formula to B2 as `=B2+1`. Excel gives 6 and DNA Calc gives 1. Calculate once and get 7 versus 2. Sort back and B1 gives 8 versus 1. The difference survives full calculation and rebuild. [Moving the formula in manual mode](ms-sortkeys-manual/scenario.json) preserves the running value in both. [Keeping the counter outside the sort](ms-sortkeys-away/scenario.json) also gives matching readings.
- [Row numbers](ms-sortkeys-rebase/scenario.json) distinguish the old value from the new increment. After exchanging rows, Excel gives 10 + 1 and 5 + 2. DNA Calc gives 1 and 2. [A two-cell cycle](ms-sortkeys-twocell/scenario.json) moves intact in Excel with both results at 6 versus 1. [Entering a cycle by moving](ms-sortkeys-newloop/scenario.json) starts at 99, then gives 100 versus 1. Sorting back restores 99.
- [Hold](ms-sortkeys-stable/scenario.json) removes even the increment. A self-reference holds 20 until the sort, then gives 20 versus 0. Turning off the self-reference restores agreement.
- [Key](ms-sortkeys-key/scenario.json) sorts a counter against 10. The first sort at step 2 moves the counter to B2, where it reads 22 versus 1. Repeating the sort at step 3 leaves A1:A2 at 1, 2 in Excel and swaps the labels back to 2, 1 in DNA Calc. Resetting the counter alone leaves the labels different. Sorting after reset restores agreement. [Perform just the first sort in manual mode](ms-sortkeys-keym/scenario.json) and the labels and readings match throughout.
- [Average](ms-sortkeys-half/scenario.json) starts at 16, takes one step towards 2 to reach 9 and then moves. B2 and the sum show 5.5 versus 1, while the direct reader `=B2` shows 9 versus 0. [Pin the reference to B1](ms-sortkeys-pin/scenario.json) so the move breaks the cycle and the readings agree. [Allow 100 iterations](ms-sortkeys-tol/scenario.json) with a maximum change of 0.000001. At step 2 the two answers straddle 2, with Excel at `n:4000000001c00000` and DNA Calc at `n:3ffffffff0000000`. [Sort the one-step result against 4](ms-sortkeys-keys/scenario.json) and the resulting labels still differ after a rebuild.

**Copying the running value**

- [Copy B1 onto itself](ms-sortkeys-same/scenario.json) with the counter at 5. At step 1 Excel gives 6 versus 1. [Enter the same formula again](ms-sortkeys-new/scenario.json) and both restart at 1.
- [Copy to B2](ms-sortkeys-copy/scenario.json) and both sources reach 6. The destination shows 6 versus 1. The recorded sum in D1 shows 11 versus 6 at that step. [Transposing the copy](ms-sortkeys-paste/scenario.json) gives the same readings. [Manual copy](ms-sortkeys-copyman/scenario.json) and [cut with a direct reference](ms-sortkeys-cutdep/scenario.json) agree throughout.
- [Fill down](ms-sortkeys-down/scenario.json) over an identical running formula and B2 still gives 6 versus 1. [Fill right](ms-sortkeys-hor/scenario.json) into a blank and the two counters add up to 12 versus 7.

**Moving an array in manual mode**

[Microsoft's spill guide](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) distinguishes the formula cell from its other results. [DNA Calc's sort code](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) checks which arrays must stay put. Here the selected rows include the entire array.

- [Children](ms-sortkeys-children/scenario.json) sorts A1:C2 on A. Each B cell spills a two-number sequence across B:C. At step 2 the B cells show 1 and 2 in both applications. Excel still has 2 and 3 in C. DNA Calc has no values there. Calculating only E1:E5 gives 5 versus 0 for `SUM(C1:C2)` and 3 versus 1 for `SUM(B1#)`. Ordinary calculation restores agreement. [Automatic mode](ms-sortkeys-autosort/scenario.json) and [no row movement](ms-sortkeys-inplace/scenario.json) agree throughout. The [legacy array](ms-sortkeys-legacy/scenario.json) also loses the second value in each row in DNA Calc.
- [Sort again on C](ms-sortkeys-childkey/scenario.json) descending at step 3. Excel puts 2 above 1 in column A. DNA Calc leaves 1 above 2. Calculation restores the spills but preserves the different order until another sort. [Sort on B](ms-sortkeys-anchoragain/scenario.json) instead and the order agrees even though the sums still differ.
- [Refresh just B1](ms-sortkeys-childrevive/scenario.json) before that second sort and the labels still differ after a rebuild. [Refresh just B2](ms-sortkeys-childlast/scenario.json) and the labels agree. [One anchor at a time](ms-sortkeys-anchorrange/scenario.json) gives 5 versus 2 for the sum of C after the first refresh and 5 in both after the second. [Editing the input before the first sort](ms-sortkeys-editkey/scenario.json) leaves both using the cached key. After refreshing B1 and the readers, C totals 8 versus 5.
- [Clear C1](ms-sortkeys-clear/scenario.json) just after sorting. Excel immediately shows `#SPILL!` in B1 versus 1 in DNA Calc. Calculation restores agreement. [Start with a blocker](ms-sortkeys-block/scenario.json) and sort in automatic mode. Excel moves the blocked formula to B2 along with the 9 blocking it. DNA Calc refuses the sort. [Leaving the blocked row in place](ms-sortkeys-blockstable/scenario.json) succeeds in both.

**A sort that changes table headings**

[Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) takes a Header argument. [Microsoft's structured reference guide](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) says renaming a column updates its references. We checked which cells became headings and when those changes appeared in formulas.

- [Body](ms-sortkeys-body/scenario.json) requests A2:B4 without a header. Sales occupies A1:B4. In Excel the initial `Cost`, 3, 1, 2 in B1:B4 become text `1`, 2, 3, text `Cost`. Row 1 changed even though the request began at row 2. F3 becomes `=SUM(Sales[1])` and returns 5. DNA Calc keeps `Cost`, sorts the three numbers and returns 6. [An ordinary range](ms-sortkeys-bodyrange/scenario.json) and [the entire table with its header declared](ms-sortkeys-bodyhead/scenario.json) agree throughout. [Descending first](ms-sortkeys-bodydesc/scenario.json) keeps the text header in place until the ascending sort at step 3.
- [A plain SUM](ms-sortkeys-noref/scenario.json) also gives 5 versus 6 with all structured readers removed. [Relative keys](ms-sortkeys-firstref/scenario.json) make the heading depend on calculation mode. The lowest key in B3 reads 1 from D3. After the sort Excel puts text `7` in B1, matching D1. Changing D1 leaves the heading at `7`. [Sort in manual mode](ms-sortkeys-firstman/scenario.json) and Excel uses text `1`, the original value. DNA Calc keeps `Cost` in both. [Including the header](ms-sortkeys-formulahead/scenario.json) restores agreement.
- [Text keys](ms-sortkeys-settled/scenario.json) change the Excel heading to `a`, then `z`. F3's formula changes at each sort, but FORMULATEXT in F4 shows the previous heading until ordinary calculation. DNA Calc retains `Cost`. [Assigning the heading directly](ms-sortkeys-rename/scenario.json) updates the readers immediately in both.
- [Repeated sort](ms-sortkeys-bodyagain/scenario.json) turns one number into text on each of the first three sorts. Excel's total goes from 6 to 5 to 3 to 0. DNA Calc keeps 6. At the fourth sort the recorded Excel formula already reads `=SUM(Sales[1])` again while FORMULATEXT still reports `=SUM(Sales[3])` until full calculation. In [manual mode](ms-sortkeys-bodym/scenario.json) the heading and formula first differ at step 2. Calculating just the readers exposes 5 versus 6 at step 3.
- [Duplicate headings](ms-sortkeys-bodydup/scenario.json) give Excel the pair `1` and `12`. DNA Calc retains `ID` and `Cost`. With [a blank key](ms-sortkeys-bodyblank/scenario.json) the old heading ends up above the blank. SUM gives 3 versus 5. [Filter out the smallest key](ms-sortkeys-bodyfilter/scenario.json) and after the sort SUM gives 4 versus 6 while SUBTOTAL gives 3 versus 5.
- [Declare a header on A2:B4](ms-sortkeys-bodyauto/scenario.json) or [select B1:B4 alone](ms-sortkeys-keycol/scenario.json) and Excel orders all three records as b, c, a with the original heading intact. DNA Calc refuses both requests as partial table sorts.

**Which column does a single-cell request mean?**

This difference comes from the two drivers. With [B2 and key 1](ms-sortkeys-cell/scenario.json), the [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L263-L268) supplies B as the key. The [DNA Calc adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario.rs#L1799-L1819) expands B2 to the surrounding block first, then takes its first column, A. At step 1 the Excel labels read `bca` versus `abc`. [A1 and key 2](ms-sortkeys-corner/scenario.json) select B on both paths and agree throughout.

**Whose filter determines which rows get sorted?**

[Sourish Atorthy](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) reports that filtering one table also affects the table beside it. We tried applying both filters in turn. The observations below use subtotals and cell order. The driver does not inspect filter menus.

- [Two rows](ms-sortkeys-adjacent/scenario.json) hold 1, 2 on the left and 2, 1 on the right. Apply `>1` on the left, then on the right. At step 2 Excel gives 1 for `SUBTOTAL(109,A2:A3)` and 2 for `SUBTOTAL(9,C2:C3)`. [Reverse the order](ms-sortkeys-swapped/scenario.json) and Excel gives 2 and 1. DNA Calc gives two zeros in both orders. [Align the rows](ms-sortkeys-aligned/scenario.json) and both agree. [Showing row 2 explicitly](ms-sortkeys-show/scenario.json) also restores agreement.
- [Let the second filter accept everything](ms-sortkeys-relax/scenario.json) and Excel gives two totals of 3 versus 2 and 1. Sorting the left table descending moves the rows only in Excel. Accepting all records on both sides restores the totals. Repeating the sort restores row order. [Start with no records accepted on the right](ms-sortkeys-gone/scenario.json) and changing only the left filter to accept everything gives 3 and 3 versus two zeros. Accepting everything on the right too restores agreement.
- [Two tables and a sort](ms-sortkeys-bothsort/scenario.json) put 3, 1, 2 in B and 1, 2, 3 in D. Filter D above 1 and then B above 1. The B subtotal at step 2 gives 5 versus 2. Sorting the left table at step 3 gives labels `cba` versus `abc`, still different after rebuild. [Making D an ordinary range](ms-sortkeys-besidetable/scenario.json) gives the same result. [In manual mode](ms-sortkeys-rmanual/scenario.json), calculating the readers after the second filter reveals 5 versus 2 at step 5.
- [Overlap only the last record](ms-sortkeys-overlaptail/scenario.json) and the B subtotal gives 5 versus 3 after the second filter. [Separate the lists vertically](ms-sortkeys-separate/scenario.json) and both agree. [Apply the table criterion first](ms-sortkeys-tableright/scenario.json) and Excel gives 3 in B's subtotal when the range is filtered at step 2. DNA Calc refuses that range filter on rows of an already filtered table.
- [Reapply after changing the table key](ms-sortkeys-tableagain/scenario.json) gives 9 in Excel at step 3. DNA Calc reports that a worksheet filter must first be enabled. [Sending the table criterion directly](ms-sortkeys-tablecriteria/scenario.json) and [reapplying to an ordinary range](ms-sortkeys-rangeagain/scenario.json) both work. This is a driver distinction. The [Excel script](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L229-L234) uses the worksheet's AutoFilter.ApplyFilter. The [DNA Calc adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L364-L400) routes the initial criterion to the table and sends the reapply command to the sheet.

Of the 68 workbooks, 44 produced different results, five encountered a refused operation and 19 matched throughout. The single-cell sort is included in the 44. Repeated observations of the five refusals account for all 124 refused readings. Separate comparisons found 490 differing constants, 133 differing formula texts and 58 differing readings of cells filled by spills across the recorded steps. The counts include repeated observations of the same difference.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-sortkeys-adjacent --case ms-sortkeys-aligned --case ms-sortkeys-anchoragain --case ms-sortkeys-anchorrange --case ms-sortkeys-autosort --case ms-sortkeys-away --case ms-sortkeys-besidetable --case ms-sortkeys-block --case ms-sortkeys-blockstable --case ms-sortkeys-body --case ms-sortkeys-bodyagain --case ms-sortkeys-bodyauto --case ms-sortkeys-bodyblank --case ms-sortkeys-bodydesc --case ms-sortkeys-bodydup --case ms-sortkeys-bodyfilter --case ms-sortkeys-bodyhead --case ms-sortkeys-bodym --case ms-sortkeys-bodyrange --case ms-sortkeys-bothsort --case ms-sortkeys-cell --case ms-sortkeys-childkey --case ms-sortkeys-childlast --case ms-sortkeys-children --case ms-sortkeys-childrevive --case ms-sortkeys-clear --case ms-sortkeys-copy --case ms-sortkeys-copyman --case ms-sortkeys-corner --case ms-sortkeys-cutdep --case ms-sortkeys-down --case ms-sortkeys-editkey --case ms-sortkeys-firstman --case ms-sortkeys-firstref --case ms-sortkeys-formulahead --case ms-sortkeys-gone --case ms-sortkeys-half --case ms-sortkeys-hor --case ms-sortkeys-inplace --case ms-sortkeys-key --case ms-sortkeys-keycol --case ms-sortkeys-keym --case ms-sortkeys-keys --case ms-sortkeys-legacy --case ms-sortkeys-manual --case ms-sortkeys-move --case ms-sortkeys-new --case ms-sortkeys-newloop --case ms-sortkeys-noref --case ms-sortkeys-overlaptail --case ms-sortkeys-paste --case ms-sortkeys-pin --case ms-sortkeys-rangeagain --case ms-sortkeys-rebase --case ms-sortkeys-relax --case ms-sortkeys-rename --case ms-sortkeys-rmanual --case ms-sortkeys-same --case ms-sortkeys-separate --case ms-sortkeys-settled --case ms-sortkeys-show --case ms-sortkeys-stable --case ms-sortkeys-swapped --case ms-sortkeys-tableagain --case ms-sortkeys-tablecriteria --case ms-sortkeys-tableright --case ms-sortkeys-tol --case ms-sortkeys-twocell --out target/sortkeys
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 68 workbooks and 465 states. Of 2,490 formula readings, 1,607 matched and 759 differed. DNA Calc refused 124 readings. A fresh Excel session reproduced all 465 states in 68 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-adjacent](ms-sortkeys-adjacent/scenario.json) | Apply the same greater-than criterion to two single-column tables with opposite data orders. | 6 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-aligned](ms-sortkeys-aligned/scenario.json) | Give the two tables the same row order and apply both filters. | 0 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-anchoragain](ms-sortkeys-anchoragain/scenario.json) | Change only the second key to the anchor column. Compare order and sums separately. | 10 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-anchorrange](ms-sortkeys-anchorrange/scenario.json) | Calculate one anchor at a time after the sort. Read both sums between the two calculations. | 8 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-autosort](ms-sortkeys-autosort/scenario.json) | Swap the same rows in automatic mode. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-away](ms-sortkeys-away/scenario.json) | Keep the counter outside the two rows being sorted. Move an ordinary formula. | 0 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-besidetable](ms-sortkeys-besidetable/scenario.json) | Filter a plain range in D, then the table in A:B. Sort after calculating. | 34 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-block](ms-sortkeys-block/scenario.json) | Sort an obstructed spill with its blocker in the same row. | 0 | 21 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-blockstable](ms-sortkeys-blockstable/scenario.json) | Repeat with the opposite direction so the obstructed spill stays put. | 0 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-body](ms-sortkeys-body/scenario.json) | Sort A2:B4 of Sales without a header. Change the new first value and sort the full table with its header. | 41 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-bodyagain](ms-sortkeys-bodyagain/scenario.json) | Repeat the sort four times. Read the structured formula and the numeric total after each sort. | 42 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodyauto](ms-sortkeys-bodyauto/scenario.json) | Keep the request at A2:B4 and change only the header flag to true. | 0 | 32 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodyblank](ms-sortkeys-bodyblank/scenario.json) | Remove the smallest key. Follow the old header and the blank in separate rows. | 28 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodydesc](ms-sortkeys-bodydesc/scenario.json) | Sort descending first so the text heading stays at the top. Then switch to ascending. | 21 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-bodydup](ms-sortkeys-bodydup/scenario.json) | Send matching column values into the header and inspect the name chosen for the second field. | 28 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodyfilter](ms-sortkeys-bodyfilter/scenario.json) | Exclude the smallest key before sorting the data rows. Read both SUM and SUBTOTAL. | 28 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodyhead](ms-sortkeys-bodyhead/scenario.json) | Include row 1 in the range and declare the header. | 0 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-bodym](ms-sortkeys-bodym/scenario.json) | Use manual mode and calculate only the readers after the header moves. | 35 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-bodyrange](ms-sortkeys-bodyrange/scenario.json) | Sort only rows 2 through 4 in the corresponding ordinary range. | 0 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-bothsort](ms-sortkeys-bothsort/scenario.json) | Apply different filters to two tables occupying the same rows. Sort the first table, filter the second again and repeat the sort. | 35 | 0 |
| [DNA Calc / Sort in the scenario adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario.rs#L1799-L1819) | [ms-sortkeys-cell](ms-sortkeys-cell/scenario.json) | Sort B2 alone with key 1. Compare the row order with the first and second columns of the surrounding range. | 42 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-childkey](ms-sortkeys-childkey/scenario.json) | Sort on column A, then on the spill results in C. Calculate and try the second sort again. | 21 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-childlast](ms-sortkeys-childlast/scenario.json) | Calculate just B2 between the two sorts, then order by C descending. | 11 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-children](ms-sortkeys-children/scenario.json) | In manual mode swap two rows containing horizontal spills. Calculate the readers before the array formulas. | 8 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-childrevive](ms-sortkeys-childrevive/scenario.json) | Calculate just B1 between the two sorts, then order by C descending. | 31 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-clear](ms-sortkeys-clear/scenario.json) | Clear C1 after it moves with a spill and read the anchor immediately. | 9 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-copy](ms-sortkeys-copy/scenario.json) | Copy a running counter onto zero and compare the copy with the source after one iteration. | 8 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-copyman](ms-sortkeys-copyman/scenario.json) | Copy the counter in manual mode before calculating. | 0 | 0 |
| [DNA Calc / Sort in the scenario adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario.rs#L1799-L1819) | [ms-sortkeys-corner](ms-sortkeys-corner/scenario.json) | Sort A1 alone with key 2 in the same block. Both paths now select B. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-cutdep](ms-sortkeys-cutdep/scenario.json) | Cut the counter to B2 with a direct reference following it. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-down](ms-sortkeys-down/scenario.json) | Fill down over another running counter with the same expression and current result. | 8 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-editkey](ms-sortkeys-editkey/scenario.json) | Change the number supplying a sort key without recalculating it. Sort by the old spill results, then calculate just B1. | 22 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-firstman](ms-sortkeys-firstman/scenario.json) | Sort the same formulas in manual mode. Calculate header readers before the sheet recalculates. | 33 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-firstref](ms-sortkeys-firstref/scenario.json) | Sort relative formulas that point into D. Change D1 after a formula reaches the header. | 30 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-formulahead](ms-sortkeys-formulahead/scenario.json) | Keep the relative formulas but include the header in the request and declare it. | 0 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-gone](ms-sortkeys-gone/scenario.json) | Reject every record on the right. Accept every record on the left and then the right. | 2 | 0 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-half](ms-sortkeys-half/scenario.json) | Move a loop that starts at 16 and averages the previous value with 2. Compare the direct reader with a sum before and after disabling iteration in the formula. | 11 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-hor](ms-sortkeys-hor/scenario.json) | Fill right over a blank and read both counters in the same row. | 8 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-inplace](ms-sortkeys-inplace/scenario.json) | Keep the same two rows in their original order with a descending sort in manual mode. | 0 | 0 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-key](ms-sortkeys-key/scenario.json) | Use the running value as a sort key against 10. Repeat the sort and read the row order in D2. Reset and sort again. | 13 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortkeys-keycol](ms-sortkeys-keycol/scenario.json) | Request a sort on B1:B4 alone, including the heading. | 0 | 32 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-keym](ms-sortkeys-keym/scenario.json) | Perform the first sort in manual mode. Switch back to automatic before sorting on the same key again. | 0 | 0 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-keys](ms-sortkeys-keys/scenario.json) | Sort the moved average against 4. Check which record stays first after disabling the loop and rebuilding. | 20 | 0 |
| [DNA Calc / Sorting a live or obstructed spill](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/actions.rs#L3123-L3175) | [ms-sortkeys-legacy](ms-sortkeys-legacy/scenario.json) | Exchange two legacy array formulas. Read both cells of each array before calculation. | 8 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-manual](ms-sortkeys-manual/scenario.json) | Move the same formula both ways in manual mode. Calculate between sorts. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-move](ms-sortkeys-move/scenario.json) | Sort a self-incrementing formula down one row. Calculate once, then sort it back. | 5 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-new](ms-sortkeys-new/scenario.json) | Re-enter the same formula in B1 without copying. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-newloop](ms-sortkeys-newloop/scenario.json) | Activate the circular branch only when the formula reaches row 2. Sort it back to end the loop. | 2 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-noref](ms-sortkeys-noref/scenario.json) | Keep only an ordinary SUM outside the sorted table. Check the top label and sum. | 4 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-overlaptail](ms-sortkeys-overlaptail/scenario.json) | Overlap just the last record of the table. Inspect the two subtotals and sort. | 28 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-paste](ms-sortkeys-paste/scenario.json) | Paste a single counter transposed and look at both values. | 8 | 0 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-pin](ms-sortkeys-pin/scenario.json) | Keep the reference to B1 absolute so moving the formula breaks the loop. | 0 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-sortkeys-rangeagain](ms-sortkeys-rangeagain/scenario.json) | Use the worksheet ApplyFilter step on an ordinary range instead of a table. | 0 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-rebase](ms-sortkeys-rebase/scenario.json) | Increment two counters by their current row numbers. Sort twice to separate old values from new increments. | 10 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-relax](ms-sortkeys-relax/scenario.json) | Accept every record on the right. Sort the left table, relax its filter and try the sort again. | 4 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-rename](ms-sortkeys-rename/scenario.json) | Assign the same new header directly. Observe the structured references before ordinary calculation. | 0 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-rmanual](ms-sortkeys-rmanual/scenario.json) | Calculate the two sets of readers separately in manual mode after each filter. | 25 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-same](ms-sortkeys-same/scenario.json) | Copy the formula back onto itself. Compare with re-entering the formula. | 8 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-separate](ms-sortkeys-separate/scenario.json) | Move the worksheet filter below the table so the rows are disjoint. | 0 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-sortkeys-settled](ms-sortkeys-settled/scenario.json) | Sort text ascending, then descending. Compare recorded formulas with FORMULATEXT after each sort. | 34 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-show](ms-sortkeys-show/scenario.json) | Explicitly show the first data row after applying both filters. Hide and show it again. | 2 | 0 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-stable](ms-sortkeys-stable/scenario.json) | Hold 20 by referring to the cell itself with no increment. Move it, calculate, then release it. | 4 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-swapped](ms-sortkeys-swapped/scenario.json) | Reverse the filter order without changing either table. | 6 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-sortkeys-tableagain](ms-sortkeys-tableagain/scenario.json) | Edit a filtered table key and use the worksheet ApplyFilter step. | 0 | 15 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-sortkeys-tablecriteria](ms-sortkeys-tablecriteria/scenario.json) | Send the table criterion again directly after the same edit. | 0 | 0 |
| [Sourish Atorthy / Separating two tables side by side](https://stackoverflow.com/questions/53496827/separating-two-tables-side-by-side-in-a-ms-excel-sheet) | [ms-sortkeys-tableright](ms-sortkeys-tableright/scenario.json) | Reverse the order by filtering the table before the plain range. | 0 | 24 |
| [Charles Williams / Excel circular references, calculation and control](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [ms-sortkeys-tol](ms-sortkeys-tol/scenario.json) | Allow up to 100 iterations with maximum change 0.000001 and compare binary64 results close to 2. | 10 | 0 |
| [Microsoft / Circular references and maximum iterations](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-sortkeys-twocell](ms-sortkeys-twocell/scenario.json) | Move both members of a two-cell loop together with the sort key. | 8 | 0 |

### Which cells supply a filtered fill

**With only one visible row, Excel can read from above the selected range and overwrite its first cell.** A hidden source, a hidden destination and a hidden spill child give different results.

[GridCraft issue 1101](https://github.com/storytold/gridcraft/issues/1101) reported that pasting replaced values between visible rows. [The associated change](https://github.com/storytold/gridcraft/pull/1175) also mentions Fill. [J Clark](https://stackoverflow.com/questions/36893933/excel-vba-filldown-not-working-when-sheet-has-an-autofilter-applied-row-cont) describes losing the intended source row after filtering. [Daniel Wullschleger](https://stackoverflow.com/questions/78482312/why-does-filldown-of-excel-vba-use-contents-of-the-cell-above-when-being-called?noredirect=1) reports that filling a single cell uses the cell above. We tested where these behaviours meet.

Every fill below requests multiple physical rows for [FillDown](https://learn.microsoft.com/en-us/office/vba/api/excel.range.filldown) or multiple columns for [FillRight](https://learn.microsoft.com/en-us/office/vba/api/excel.range.fillright). The [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L270-L271) calls those methods directly. The [DNA Calc scenario adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario.rs#L1822-L1854) sends a Copy from the first row or column over the remainder. The results compare these two paths. They do not establish how a selection dragged in either application's UI behaves.

**The source changes with the visible rows**

- [Header](ms-fillrows-header/scenario.json) requests C2:C6 and leaves only C2 visible. Excel replaces 17 in C2 with the text `line` from C1 at step 2. DNA Calc keeps C2 and fills the other four rows with 17. With only [the middle row](ms-fillrows-middle/scenario.json) visible, Excel uses the hidden cell immediately above it, so C4 becomes 33 versus 17.
- [Above](ms-fillrows-above/scenario.json) fills C3:C5. Only C3 is visible. Excel rebases the formula above it to `=B3+1`, replacing `=B3+2`, which DNA Calc keeps. Changing B3 to 3 gives 4 versus 5. With only [the bottom row](ms-fillrows-bottom/scenario.json) visible, Excel uses the formula from C4 to get `=B5+4`. With [both ends visible](ms-fillrows-ends/scenario.json), it uses C3 and gets `=B5+2`, as DNA Calc does. C4 itself still differs.
- With [two separated rows](ms-fillrows-two/scenario.json), Excel copies the first visible value, 33, into C5. DNA Calc uses 17. [Start](ms-fillrows-start/scenario.json) leaves a contiguous pair visible, with the same change of source. [Reject every row](ms-fillrows-none/scenario.json) and both engines use all the rows.

**Hidden destinations and dependencies**

- [Gap](ms-fillrows-gap/scenario.json) filters out row 3. Excel leaves 33 there at step 2 and writes `=B4*10` below it. DNA Calc also writes `=B3*10` in the gap. Editing B3 to 7 takes C3 to 70 only in DNA Calc. Removing the filter reveals the difference in SUBTOTAL(109). Another fill restores agreement. [Hide](ms-fillrows-hide/scenario.json) manually hides the same row and both engines write the formula.
- [Reapply](ms-fillrows-reapply/scenario.json) changes the rejected key to a match. Excel still skips the row until the filter is reapplied. [Equal](ms-fillrows-equal/scenario.json) keeps the original destination at 200 in both engines on FillRight. ISFORMULA distinguishes them immediately. Editing B3 after removing the filter leaves 200 in Excel versus 700 in DNA Calc. [Across](ms-fillrows-across/scenario.json) puts a blank on the left of the skipped row. Excel keeps 99 in D3 until the next unfiltered fill. DNA Calc clears D3 on the first fill.

**Matching formula text can hide a different cached value**

- [Cache](ms-fillrows-cache/scenario.json) starts with the same relative formula in every row. At step 5 the filtered C3 keeps its old 20 in Excel. DNA Calc copies the source cache of 10 even though the text still reads `=B3*10`. Refreshing just the readers gives 40 versus 30 for the column sum. Application calculation restores agreement. [Removing the filter from the experiment](ms-fillrows-refresh/scenario.json) also restores agreement.
- [Dirty](ms-fillrows-dirty/scenario.json) refreshes only C2 before filling two columns. Excel copies 70 and the stale 11 into row 4 and leaves C3:D3 empty. At step 6 the column totals are 140 and 22 versus 210 and 33 in DNA Calc. [Side](ms-fillrows-side/scenario.json) fills right over matching formulas. At step 5 D3 holds 200 versus 20. Calculating just the totals gives 250 versus 70 for SUM, then application calculation restores agreement.

**Spill anchors and spill children**

- [Block](ms-fillrows-block/scenario.json) leaves space for the top spill to grow. Excel gives 39 on filling, then 49 when the top array expands into the filtered row. DNA Calc puts an anchor in the gap, producing `#SPILL!` before and after expansion. Both engines agree after shrinking the top array, clearing C3 and growing it again. [Filling without a filter](ms-fillrows-open/scenario.json) produces the same obstructions in both engines.
- [Retain](ms-fillrows-retain/scenario.json) starts a second spill on the filtered row. Excel leaves three values totalling 93 there while DNA Calc replaces them with two totalling 21. [Children](ms-fillrows-children/scenario.json) fills right from a vertical array. In both engines the new anchors spill into the filtered row.

**The effective filter reaches past the requested rectangle**

[A report on Stack Overflow](https://stackoverflow.com/questions/76410245/vba-autofilter-filtering-out-rows-outside-of-set-range) describes AutoFilter excluding rows below the supplied range. The [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L229-L234) passes the range directly to AutoFilter. The [DNA Calc adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L364-L383) passes its area to EnableColumn. The following measurements use formulas and filled values. The driver does not record the actual AutoFilter address.

- [One more record](ms-fillrows-remote-min/scenario.json) asks for A1:B3. Rows 2 through 4 contain keys x, y, y and amounts 1, 2, 4. At step 1, Excel's subtotal of B2:B4 gives 1 versus 5. But the subtotal of B4 alone still gives 4 in both engines. Reapplying the same criterion takes that second Excel result to 0. [A matching last record](ms-fillrows-remote-hit/scenario.json) gives 9 versus 13 for B2:B5. Reapplying takes Excel’s subtotal of B4:B5 from 12 to 8. [Specifying only the header](ms-fillrows-remote-header/scenario.json) leaves the subtotal at 15 until reapplication, then Excel gives 1 and DNA Calc gives 15.
- [A blank separator](ms-fillrows-remote-gap/scenario.json) leaves the last 8 visible in both engines. Putting 5 in [C4](ms-fillrows-remote-near/scenario.json) gives 1 versus 9 on filtering. Move just that 5 to [D4](ms-fillrows-remote-far/scenario.json) and both give 9. [Adding a key after filtering](ms-fillrows-remote-late/scenario.json) first separates the totals on reapplication.
- [Reader scope](ms-fillrows-remote-read/scenario.json) places 4 and 8 below the list. After filtering, the direct `SUBTOTAL(109,B4:B5)` in Excel still gives 12. Add `+0*B2` or use OFFSET for the same range and Excel gives 0 immediately. Ordinary, sheet and range calculation leave the direct result at 12. Full calculation takes it to 0. DNA Calc keeps 12. In [manual mode](ms-fillrows-remote-manual/scenario.json), calculating F1:M1 at step 3 already gives 0 in Excel. [Explicitly including both records](ms-fillrows-remote-explicit/scenario.json) restores agreement throughout.
- [Outside key](ms-fillrows-outer/scenario.json) specifies A2:B5 and requests a key found only in A6. The subtotal in F2 gives 90 versus 240. Excel fills just C6 and D6, both with 50. DNA Calc writes 30 into C4:C8 and D3:D8. [Below the list](ms-fillrows-outside/scenario.json) selects only rejected rows, so both engines fill all three rows even though F2 gave 110 versus 320 after filtering. [An active criterion that accepts everything](ms-fillrows-active/scenario.json) still allows a subsequent manual hide to exclude a row from both fills in Excel. C7 and D7 retain 70 and 7 versus 30 in both cells in DNA Calc.

Across 34 workbooks, 26 differed and eight matched throughout. There were no refusals. In addition to the formula results below, 112 constant readings, 32 formula texts and four spill readings differed. Counts include repeated observations across steps.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-fillrows-above --case ms-fillrows-across --case ms-fillrows-active --case ms-fillrows-block --case ms-fillrows-bottom --case ms-fillrows-cache --case ms-fillrows-children --case ms-fillrows-dirty --case ms-fillrows-ends --case ms-fillrows-equal --case ms-fillrows-gap --case ms-fillrows-header --case ms-fillrows-hide --case ms-fillrows-middle --case ms-fillrows-none --case ms-fillrows-open --case ms-fillrows-outer --case ms-fillrows-outside --case ms-fillrows-reapply --case ms-fillrows-refresh --case ms-fillrows-remote-explicit --case ms-fillrows-remote-far --case ms-fillrows-remote-gap --case ms-fillrows-remote-header --case ms-fillrows-remote-hit --case ms-fillrows-remote-late --case ms-fillrows-remote-manual --case ms-fillrows-remote-min --case ms-fillrows-remote-near --case ms-fillrows-remote-read --case ms-fillrows-retain --case ms-fillrows-side --case ms-fillrows-start --case ms-fillrows-two --out target/fillrows
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 34 workbooks and 293 states. Of 2,076 formula readings, 1,647 matched and 429 differed. A fresh Excel session reproduced all 293 states in 34 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Daniel Wullschleger / FillDown with a one-cell range](https://stackoverflow.com/questions/78482312/why-does-filldown-of-excel-vba-use-contents-of-the-cell-above-when-being-called?noredirect=1) | [ms-fillrows-above](ms-fillrows-above/scenario.json) | Use a formula above the selection and leave only the top row visible. Change its new input. | 40 | 0 |
| [Microsoft / Range.FillRight](https://learn.microsoft.com/en-us/office/vba/api/excel.range.fillright) | [ms-fillrows-across](ms-fillrows-across/scenario.json) | Fill right from a column containing a blank in the rejected row. Remove the filter and repeat. | 5 | 0 |
| [DNA Calc / Fill operation in the scenario adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario.rs#L1822-L1854) | [ms-fillrows-active](ms-fillrows-active/scenario.json) | Accept every key, hide row 7 by hand and fill down and right over it while the filter remains active. | 24 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-fillrows-block](ms-fillrows-block/scenario.json) | Skip a potential spill anchor, then grow the top spill into the skipped row. Remove the filter, shrink the spill and clear the middle cell. | 18 | 0 |
| [Daniel Wullschleger / FillDown with a one-cell range](https://stackoverflow.com/questions/78482312/why-does-filldown-of-excel-vba-use-contents-of-the-cell-above-when-being-called?noredirect=1) | [ms-fillrows-bottom](ms-fillrows-bottom/scenario.json) | Leave the final row visible and identify which relative formula Excel copies into it. | 30 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculate) | [ms-fillrows-cache](ms-fillrows-cache/scenario.json) | Filter out a row whose formula already matches the fill. Compare cached values after two fills with a range calculation between them. | 22 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-fillrows-children](ms-fillrows-children/scenario.json) | Fill right from a vertical spill and check whether the new spills also occupy the filtered row. | 0 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculate) | [ms-fillrows-dirty](ms-fillrows-dirty/scenario.json) | Refresh the top of one column in a pair, then fill the other column with its old cached value. Calculate readers and then the sheet. | 35 | 0 |
| [Exceljet / Fill down from cell above](https://exceljet.net/shortcuts/fill-down-from-cell-above) | [ms-fillrows-ends](ms-fillrows-ends/scenario.json) | Leave two visible rows and check whether the final row still uses its immediate predecessor. | 18 | 0 |
| [Microsoft / Range.FillRight](https://learn.microsoft.com/en-us/office/vba/api/excel.range.fillright) | [ms-fillrows-equal](ms-fillrows-equal/scenario.json) | Fill right through a filtered row whose destination already equals the formula result. Change its input after removing the filter. | 11 | 0 |
| [GridCraft / Filtered edits and Fill](https://github.com/storytold/gridcraft/pull/1175) | [ms-fillrows-gap](ms-fillrows-gap/scenario.json) | Filter out the middle destination and edit its input. Remove the filter and fill again. | 10 | 0 |
| [Daniel Wullschleger / FillDown with a one-cell range](https://stackoverflow.com/questions/78482312/why-does-filldown-of-excel-vba-use-contents-of-the-cell-above-when-being-called?noredirect=1) | [ms-fillrows-header](ms-fillrows-header/scenario.json) | Leave only the first row visible. Check whether the header above the selected rectangle replaces its value. | 16 | 0 |
| [GridCraft / Filtered edits and Fill](https://github.com/storytold/gridcraft/pull/1175) | [ms-fillrows-hide](ms-fillrows-hide/scenario.json) | Hide the middle row manually, then perform the same fill and input edit. | 0 | 0 |
| [Daniel Wullschleger / FillDown with a one-cell range](https://stackoverflow.com/questions/78482312/why-does-filldown-of-excel-vba-use-contents-of-the-cell-above-when-being-called?noredirect=1) | [ms-fillrows-middle](ms-fillrows-middle/scenario.json) | Leave only row 4 visible and distinguish the cell just above it from the first cell in the rectangle. | 12 | 0 |
| [J Clark / FillDown with a hidden source row](https://stackoverflow.com/questions/36893933/excel-vba-filldown-not-working-when-sheet-has-an-autofilter-applied-row-cont) | [ms-fillrows-none](ms-fillrows-none/scenario.json) | Reject every row of the same fill rectangle. | 0 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-fillrows-open](ms-fillrows-open/scenario.json) | Fill every row and grow the top spill with an intervening formula present. Shrink the top spill and clear the intervening formula. | 0 | 0 |
| [halma562 / AutoFilter outside the set range](https://stackoverflow.com/questions/76410245/vba-autofilter-filtering-out-rows-outside-of-set-range) | [ms-fillrows-outer](ms-fillrows-outer/scenario.json) | Request a key found only below A2:B5. Fill down and right over all the data, including the extra rows. | 30 | 0 |
| [halma562 / AutoFilter outside the set range](https://stackoverflow.com/questions/76410245/vba-autofilter-filtering-out-rows-outside-of-set-range) | [ms-fillrows-outside](ms-fillrows-outside/scenario.json) | Fill only rows below A2:B5, with every one of those rows rejected by the criterion. | 6 | 0 |
| [Microsoft / AutoFilter.ApplyFilter](https://learn.microsoft.com/en-us/office/vba/api/excel.autofilter.applyfilter) | [ms-fillrows-reapply](ms-fillrows-reapply/scenario.json) | Change the rejected key, fill before and after reapplying the criterion, then edit the previously skipped input. | 7 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculate) | [ms-fillrows-refresh](ms-fillrows-refresh/scenario.json) | Run the same fill on all rows. Compare cached values after two fills with a range calculation between them. | 0 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-fillrows-remote-explicit](ms-fillrows-remote-explicit/scenario.json) | Extend the requested filter itself to the final record. Repeat the same reader calculations. | 0 | 0 |
| [Microsoft / Range.CurrentRegion](https://learn.microsoft.com/en-us/office/vba/api/excel.range.currentregion) | [ms-fillrows-remote-far](ms-fillrows-remote-far/scenario.json) | Move the lone number from C4 to D4. Leave the same two data blocks in place. | 0 | 0 |
| [Microsoft / Range.CurrentRegion](https://learn.microsoft.com/en-us/office/vba/api/excel.range.currentregion) | [ms-fillrows-remote-gap](ms-fillrows-remote-gap/scenario.json) | Leave a completely blank row before the last record. | 0 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-fillrows-remote-header](ms-fillrows-remote-header/scenario.json) | Request only the header, calculate, then reapply the same criterion and recalculate. | 10 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-fillrows-remote-hit](ms-fillrows-remote-hit/scenario.json) | Let just the final record below the stated end of the list match the criterion. | 12 | 0 |
| [halma562 / AutoFilter outside the set range](https://stackoverflow.com/questions/76410245/vba-autofilter-filtering-out-rows-outside-of-set-range) | [ms-fillrows-remote-late](ms-fillrows-remote-late/scenario.json) | Add a key to a blank separator row after filtering, reapply, then switch the filter off and on again. | 8 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-fillrows-remote-manual](ms-fillrows-remote-manual/scenario.json) | Hold calculation through filtering. Request just the readers before reapplying and clearing. | 32 | 0 |
| [halma562 / AutoFilter outside the set range](https://stackoverflow.com/questions/76410245/vba-autofilter-filtering-out-rows-outside-of-set-range) | [ms-fillrows-remote-min](ms-fillrows-remote-min/scenario.json) | Filter A1:B3 above one more record. Compare a subtotal crossing the boundary with a subtotal of just the last value. | 6 | 0 |
| [Microsoft / Range.CurrentRegion](https://learn.microsoft.com/en-us/office/vba/api/excel.range.currentregion) | [ms-fillrows-remote-near](ms-fillrows-remote-near/scenario.json) | Put a lone number in C4, diagonally adjacent to B3 and B5. Leave both cells in A4:B4 blank. | 12 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-fillrows-remote-read](ms-fillrows-remote-read/scenario.json) | Calculate the worksheet, then a range containing direct, indirect and dependent readers of the same two rows. | 24 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-fillrows-retain](ms-fillrows-retain/scenario.json) | Fill down across a rejected row containing an existing three-cell spill. Inspect both the anchor and its children. | 8 | 0 |
| [Microsoft / Range.FillRight](https://learn.microsoft.com/en-us/office/vba/api/excel.range.fillright) | [ms-fillrows-side](ms-fillrows-side/scenario.json) | Fill right over matching formulas in manual mode. Calculate only the total before refreshing all formulas. | 3 | 0 |
| [J Clark / FillDown with a hidden source row](https://stackoverflow.com/questions/36893933/excel-vba-filldown-not-working-when-sheet-has-an-autofilter-applied-row-cont) | [ms-fillrows-start](ms-fillrows-start/scenario.json) | Reject the first row and check which cell supplies the next visible row. | 18 | 0 |
| [J Clark / FillDown with a hidden source row](https://stackoverflow.com/questions/36893933/excel-vba-filldown-not-working-when-sheet-has-an-autofilter-applied-row-cont) | [ms-fillrows-two](ms-fillrows-two/scenario.json) | Select two separated rows after rejecting the first. Compare the first visible value with the hidden intervening value. | 12 | 0 |

### When Rate is both a range name and a function

**A correct opening value can hide a missing formula.** In [Bare](ms-lineedit-bare/scenario.json), Rate is A4:A6 and Band is A5:B5. Excel reads `=SUM(Band Rate)` as the sum of the one cell in both ranges, A5. Excel saves 4 in D1. DNA Calc also shows 4, but ISFORMULA is already false at step 0. Set A5 to 9. Excel gives 9 and its dependent gives 90. DNA Calc keeps 4 and 40 through full calculation and rebuild. [Changing just the name to FixedRate](ms-lineedit-neutral/scenario.json) makes both engines agree.

[Excel TV](https://excel.tv/intersection-operator-with-named-ranges-excel-tips-and-tricks/) demonstrates a two-way lookup using a space between names. [Microsoft](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) describes that space as the intersection of two references. We varied whether a name doubles as the spelling of a function, where it appears, and how the formula enters the workbook.

The [entry check](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L552-L578) treats a bare function spelling as an invalid intersection operand, including under parentheses. The [worksheet loader](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-doc/src/load/sheet.rs#L427-L458) can retain the cached scalar of a rejected formula as a constant. These are implementation clues. In [the saved file](ms-lineedit-bare/book.xlsx), D1 contains both `SUM(Band Rate)` and its cached 4. The DNA Calc replay reports a constant.

**Which expressions stay live**

- [Operators](ms-lineedit-operators/scenario.json) puts Rate on either side of the space and also pairs it with a literal address. In Excel the common cell moves to A6 when row 5 is inserted. Writing 13 into the new row leaves the result alone. Writing 17 into A6 updates it. DNA Calc keeps 4. The colon, union and ordinary SUM of Rate still track edits in both engines.
- [Methods](ms-lineedit-methods/scenario.json) compares the bare name with parentheses, INDEX, an alias and the [INDIRECT lookup technique](https://trumpexcel.com/intersect-operator-in-excel/). Parentheses alone leave the discrepancy in place. The alias and the two functions retain the dependency. Both engines agree when the [intersection is defined in a name](ms-lineedit-definition/scenario.json) or [Rate is local to LET](ms-lineedit-local/scenario.json). The saved LET formula qualifies the local variable as `_xlpm.Rate`.
- [Missing](ms-lineedit-missing/scenario.json) begins with disjoint areas. Moving Band turns the cached `#NULL!` into 4 and then 9 in Excel. DNA Calc retains the error. [Branch](ms-lineedit-branch/scenario.json) starts with 5 in the other IF branch. Selecting the intersection later gives 9 in Excel and 5 in DNA Calc.
- [Relative](ms-lineedit-relative/scenario.json) is the structural edit that led to this group. The sum over the overlap of Growing and Fixed starts at 14. Deleting the first row of Growing, its absolute endpoint, takes Excel to `#REF!` while DNA Calc keeps 14. Summing Fixed alone gives 12 in both. [Manual](ms-lineedit-manual/scenario.json) calculates D1 alone at step 4. Excel updates D1 to 9, then G1 to 90 only on the next reader calculation. Deleting the crossing row and calculating the sheet yields `#REF!` in both Excel cells. DNA Calc stays at 4 and 40. [Drop](ms-lineedit-drop/scenario.json) removes Rate completely and redirects it to column B. Excel gives `#NAME?`, then 40 and 67. DNA Calc keeps 4.

**Opening, entering and renaming**

- The driver uses [Formula2](https://learn.microsoft.com/en-us/office/vba/api/excel.range.formula2) for [formula entry](ms-lineedit-enter/scenario.json) and [Formula](https://learn.microsoft.com/en-us/office/vba/api/excel.range.formula) for [type](ms-lineedit-type/scenario.json). Excel accepts both and DNA Calc refuses both edits at step 1. [FixedRate](ms-lineedit-ordinary/scenario.json) enters normally.
- [Days on open](ms-lineedit-days-open/scenario.json) and [Days on entry](ms-lineedit-days-enter/scenario.json) use the same expression. Both engines retain and update the saved Days formula. Enter it after opening and DNA Calc refuses it. See the [separate check for function spellings in a file](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L693-L711).
- [Rename](ms-lineedit-rename/scenario.json) changes Rate to FixedRate. After the rename, editing A5 still gives 9 versus 4. Re-entering the formula with its new spelling restores agreement. [Reverse](ms-lineedit-reverse/scenario.json) introduces Rate by renaming FixedRate. Excel updates the formula text, while DNA Calc [refuses the rename](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/name_change.rs#L337-L348). Compare a [neutral rename](ms-lineedit-retitle/scenario.json) and the [same new name in SUM alone](ms-lineedit-simple-rename/scenario.json).

**The size of the overlap at open**

[Grow](ms-lineedit-grow/scenario.json) starts with one cell in common. [Spill](ms-lineedit-spill/scenario.json) starts with two. Both use `=Rate Band` and then expand to three cells before shrinking to one. With one cell initially, DNA Calc reports a constant and keeps 4 while the Excel sum reaches 19. With two cells initially, DNA Calc refuses to compile the array formula at open (`IntersectionOperand`). [Resize](ms-lineedit-resize/scenario.json) uses FixedRate for the same two-cell start. Both engines follow the change from 2 rows to 3 and then 1. The saved array extents in D1 are `D1` in Grow and `D1:D2` in Spill and Resize.

Ten workbooks show formula or value mismatches, eight match throughout and five encounter refusals. The 107 refused readings come from three entry operations, one rename and one array formula that cannot compile. The replay also reports six differing spill cell readings. Repeated readings of affected cells are included in those counts.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-lineedit-bare --case ms-lineedit-branch --case ms-lineedit-days-enter --case ms-lineedit-days-open --case ms-lineedit-definition --case ms-lineedit-drop --case ms-lineedit-enter --case ms-lineedit-grow --case ms-lineedit-local --case ms-lineedit-manual --case ms-lineedit-methods --case ms-lineedit-missing --case ms-lineedit-neutral --case ms-lineedit-operators --case ms-lineedit-ordinary --case ms-lineedit-relative --case ms-lineedit-rename --case ms-lineedit-resize --case ms-lineedit-retitle --case ms-lineedit-reverse --case ms-lineedit-simple-rename --case ms-lineedit-spill --case ms-lineedit-type --out target/lineedit
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 23 workbooks and 140 states. Of 730 formula readings, 356 matched and 267 differed. DNA Calc refused 107 readings. A fresh Excel session reproduced all 140 states in 23 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Excel TV / Using the Intersection Operator with Named Ranges](https://excel.tv/intersection-operator-with-named-ranges-excel-tips-and-tricks/) | [ms-lineedit-bare](ms-lineedit-bare/scenario.json) | Edit the one cell common to Band and Rate. Check formula identity and the first dependent. | 11 | 0 |
| [DNA Calc / Stored formula repair](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-doc/src/load/sheet.rs#L427-L458) | [ms-lineedit-branch](ms-lineedit-branch/scenario.json) | Open with the intersection in an unused IF branch and then select it. Inspect the value saved from the first branch. | 19 | 0 |
| [DNA Calc / Catalogue lookup on load](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L693-L711) | [ms-lineedit-days-enter](ms-lineedit-days-enter/scenario.json) | Enter the intersection using Formula2 with a range named Days. Edit the shared input. | 0 | 16 |
| [DNA Calc / Catalogue lookup on load](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L693-L711) | [ms-lineedit-days-open](ms-lineedit-days-open/scenario.json) | Open the saved intersection with a range named Days. Edit the shared input. | 0 | 0 |
| [Microsoft / Names in formulas](https://support.microsoft.com/en-us/excel/names-in-formulas) | [ms-lineedit-definition](ms-lineedit-definition/scenario.json) | Use the intersection as a defined formula instead of putting the space operator in the worksheet cell. | 0 | 0 |
| [Microsoft / Names in formulas](https://support.microsoft.com/en-us/excel/names-in-formulas) | [ms-lineedit-drop](ms-lineedit-drop/scenario.json) | Remove the definition and bind the same spelling to column B. Observe the error and its recovery. | 24 | 0 |
| [Microsoft / Range.Formula2](https://learn.microsoft.com/en-us/office/vba/api/excel.range.formula2) | [ms-lineedit-enter](ms-lineedit-enter/scenario.json) | Enter the intersection using Formula2 with a range named Rate. Edit the shared input. | 0 | 16 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-lineedit-grow](ms-lineedit-grow/scenario.json) | Open with one common cell and expand to three. Contrast the same expression opened with two cells. | 35 | 0 |
| [Microsoft / LET function](https://support.microsoft.com/en-us/excel/functions/let-function) | [ms-lineedit-local](ms-lineedit-local/scenario.json) | Bind Rate inside LET instead of defining a workbook name. Compare an ordinary local label. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-lineedit-manual](ms-lineedit-manual/scenario.json) | Calculate readers first, then the intersection, then its readers again. Delete the crossing row and recreate the address. | 51 | 0 |
| [TrumpExcel / Intersect Operator in Excel](https://trumpexcel.com/intersect-operator-in-excel/) | [ms-lineedit-methods](ms-lineedit-methods/scenario.json) | Compare grouping, INDEX, INDIRECT and a second name for the same range. Redirect the other operand. | 35 | 0 |
| [Correct a #NULL! error](https://support.microsoft.com/en-us/excel/correct-a-null-error) | [ms-lineedit-missing](ms-lineedit-missing/scenario.json) | Start with disjoint names, move Band over the data, then separate them again. | 22 | 0 |
| [Excel TV / Using the Intersection Operator with Named Ranges](https://excel.tv/intersection-operator-with-named-ranges-excel-tips-and-tricks/) | [ms-lineedit-neutral](ms-lineedit-neutral/scenario.json) | Edit the one cell common to Band and FixedRate. Check formula identity and the first dependent. | 0 | 0 |
| [Microsoft / Calculation operators and precedence](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) | [ms-lineedit-operators](ms-lineedit-operators/scenario.json) | Compare intersection in both orders with a range, a union and the name alone. Move the crossing row and then change it. | 33 | 0 |
| [Microsoft / Range.Formula2](https://learn.microsoft.com/en-us/office/vba/api/excel.range.formula2) | [ms-lineedit-ordinary](ms-lineedit-ordinary/scenario.json) | Enter the intersection using Formula2 with a range named FixedRate. Edit the shared input. | 0 | 0 |
| [DNA Calc / Mixed range endpoints](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/reference/transform.rs#L869-L877) | [ms-lineedit-relative](ms-lineedit-relative/scenario.json) | Delete the fixed end of a mixed range named Growing. Compare the overlap with a plain sum of the same fixed block. | 27 | 0 |
| [Microsoft / Names in formulas](https://support.microsoft.com/en-us/excel/names-in-formulas) | [ms-lineedit-rename](ms-lineedit-rename/scenario.json) | Rename the colliding name and change its input before re-entering the formula under the new spelling. | 10 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-lineedit-resize](ms-lineedit-resize/scenario.json) | Resize the overlap with FixedRate from two cells to three and then one. Check the spill and former children. | 0 | 0 |
| [DNA Calc / Checking an intersection operand](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L552-L578) | [ms-lineedit-retitle](ms-lineedit-retitle/scenario.json) | Rename a neutral operand to another neutral spelling, edit the crossing cell and insert a row. | 0 | 0 |
| [DNA Calc / Checking an intersection operand](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L552-L578) | [ms-lineedit-reverse](ms-lineedit-reverse/scenario.json) | Introduce the same spelling by renaming a live reference after opening. Edit the input and move its row. | 0 | 24 |
| [DNA Calc / Checking an intersection operand](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/entry.rs#L552-L578) | [ms-lineedit-simple-rename](ms-lineedit-simple-rename/scenario.json) | Rename to Rate where the name is used only as a SUM argument. | 0 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-lineedit-spill](ms-lineedit-spill/scenario.json) | Resize the overlap with Rate from two cells to three and then one. Check the spill and former children. | 0 | 35 |
| [Microsoft / Range.Formula](https://learn.microsoft.com/en-us/office/vba/api/excel.range.formula) | [ms-lineedit-type](ms-lineedit-type/scenario.json) | Enter the intersection using Formula with a range named Rate. Edit the shared input. | 0 | 16 |

### What survives a filtered copy

[Microsoft's desktop instructions](https://support.microsoft.com/en-us/excel/copy-visible-cells-only) describe hidden cells being copied by default and consecutive placement at the destination. [ASAP Utilities](https://www.asap-utilities.com/blog/problem-with-copying-filtered-data-in-excel-2007-workaround/) reported that selecting a header or the entire list before filtering affected copying in Excel 2007. We fixed the list range and varied the **rows inside the copied rectangle** and the transfer method. The observations below apply to the recorded Windows build.

The Excel driver calls [Range.Copy with a destination](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) for `copy`. For the other two operations it copies to the clipboard, then calls [PasteSpecial](https://learn.microsoft.com/en-us/office/vba/api/excel.range.pastespecial) with [Values or transposed All](https://learn.microsoft.com/en-us/office/vba/api/excel.xlpastetype), without skipping blanks. No operation requests visible cells explicitly. DNA Calc's [scenario adapter](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L430-L450) takes a snapshot for those two pastes. Each test uses a single starting cell for the destination.

**Which rows get written**

- [Tail](ms-pastegrid-tail/scenario.json) filters the middle of 1, 2, 4. At step 2 Excel writes 1 and 4. The formula already in F10 survives and changes from 20 to 40 on the next edit. DNA Calc writes all three numbers, replacing that formula with 4. Removing the filter leaves the difference in place. Pasting again clears it. [Hiding row 3 by hand](ms-pastegrid-hide/scenario.json) copies all three in both engines.
- [Reapply](ms-pastegrid-reapply/scenario.json) changes the rejected key to a match. At step 3 Excel still omits the row, giving 5 versus 7. After reapplying, both pastes give 7. [Show](ms-pastegrid-show/scenario.json) shows the rejected row without changing the key. Both paste all three. After reapplying, Excel overwrites just the first two, leaving 1, 4, 4 and a sum of 9 at step 5 versus 7 in DNA Calc. [Target](ms-pastegrid-target/scenario.json) pastes **into** a filtered destination. Both write 7 into the hidden F3 and report 21 for SUM and 14 for SUBTOTAL(109) before the filter is removed.
- [Distant](ms-pastegrid-distant/scenario.json) filters A1:B4 and manually hides row 7. Even D6:D8, entirely outside that list, transfers at step 3 as 6 and 8 in Excel versus 6, 7 and 8 in DNA Calc. [Accept](ms-pastegrid-accept/scenario.json) reproduces this with a criterion accepting every key. Showing row 7 or removing the filter before pasting again restores the three values.
- [Blank](ms-pastegrid-blank/scenario.json) distinguishes the empty string in the first row from a real blank in the last. At step 2 in Excel that blank clears F9 and the adjacent error reaches G9. DNA Calc writes the middle row there instead.

**Which formulas stay live**

- [Split](ms-pastegrid-split/scenario.json) copies two separated pairs. At step 2 Excel writes constants, so editing F8 to 7 leaves G8 at 11. DNA Calc retains `=F8+10` and G8 becomes 17. [Equal](ms-pastegrid-equal/scenario.json) keeps the first two output pairs identical in value and catches the difference using ISFORMULA before any edit. [Bits](ms-pastegrid-bits/scenario.json) keeps the exact first value `3ff0000000000001` on both sides. The next cell gets the smallest positive normal binary64 value in Excel versus 0.25 in DNA Calc.
- [Block](ms-pastegrid-block/scenario.json) leaves two adjacent rows visible. Excel keeps live formulas in that pair. G8 now follows F8 from 22 to 27, while DNA Calc copies the first source row and goes from 11 to 17. [Empty](ms-pastegrid-empty/scenario.json) rejects every row, yet both engines copy all three pairs with formulas. [Column](ms-pastegrid-column/scenario.json) copies a formula without its input. Even after E8 changes to 500 the Excel constant in F8 stays 11, while DNA Calc updates 110 to 510. [Hidden](ms-pastegrid-hidden/scenario.json) copies only the rejected cell and both engines rebase its reference to E8.
- [Axis](ms-pastegrid-axis/scenario.json) uses transposed All across the same gap. Excel keeps the formulas and puts `=G8+40` in G9 where DNA Calc puts `=G8+20`. [Running](ms-pastegrid-running/scenario.json) shows a dependency **outside** the pasted area. At step 2 Excel gives G9 the formula `=SUM($E8:G8)` and DNA Calc gives it `=SUM($F8:G8)`. Setting E8 from 100 to 200 moves only the Excel result, from 105 to 205. After unfiltering and pasting again both give 3.
- In manual mode, refresh C2 alone and leave C4 stale. The transfers first differ at step 6. [Values](ms-pastegrid-partial-values/scenario.json), [direct Copy](ms-pastegrid-partial-copy/scenario.json) and [transpose](ms-pastegrid-partial-transpose/scenario.json) all transfer 70 and the cached 40 in Excel. Calculating only the readers at step 7 gives 126 versus 148. After application calculation the Excel total stays 126 for values and direct Copy, but rises to 176 for transpose because the pasted formula now reads 9. DNA Calc stays at 148 for values and rises to 198 for both formula transfers.

**Spill anchors and children**

[Direct Copy](ms-pastegrid-split-spill/scenario.json) of a filtered SEQUENCE transfers 10 and 12 as constants in Excel. DNA Calc creates a second live three-row spill totalling 33. Copying the [anchor alone](ms-pastegrid-anchor/scenario.json) gives that full spill in both. [Values from the children](ms-pastegrid-children/scenario.json) gives 12 versus 23 for the destination sum. [Transposing the children](ms-pastegrid-child-axis/scenario.json) leaves the destination empty in both. [Transposing the whole spill](ms-pastegrid-rotate/scenario.json) creates a vertical 3 by 1 spill in Excel. DNA Calc [refuses this operation](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/copy.rs#L714-L746) at step 2. All 28 refused readings follow from that one edit.

Across the group, 18 workbooks diverged, six controls matched and one operation was refused. The replay also flags 119 constant readings, 12 formula texts and eight spill cell readings. These counts include repeated observations of the same cells.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-pastegrid-accept --case ms-pastegrid-anchor --case ms-pastegrid-axis --case ms-pastegrid-bits --case ms-pastegrid-blank --case ms-pastegrid-block --case ms-pastegrid-child-axis --case ms-pastegrid-children --case ms-pastegrid-column --case ms-pastegrid-distant --case ms-pastegrid-empty --case ms-pastegrid-equal --case ms-pastegrid-hidden --case ms-pastegrid-hide --case ms-pastegrid-partial-copy --case ms-pastegrid-partial-transpose --case ms-pastegrid-partial-values --case ms-pastegrid-reapply --case ms-pastegrid-rotate --case ms-pastegrid-running --case ms-pastegrid-show --case ms-pastegrid-split --case ms-pastegrid-split-spill --case ms-pastegrid-tail --case ms-pastegrid-target --out target/pastegrid
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 25 workbooks and 205 states. Of 1,508 formula readings, 1,218 matched and 262 differed. DNA Calc refused 28 readings. A fresh Excel session reproduced all 205 states in 25 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [ASAP Utilities / Problem with copying filtered data in Excel 2007](https://www.asap-utilities.com/blog/problem-with-copying-filtered-data-in-excel-2007-workaround/) | [ms-pastegrid-accept](ms-pastegrid-accept/scenario.json) | Accept every key before manually hiding row 7 below the list. Repeat with the filter off. | 2 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-anchor](ms-pastegrid-anchor/scenario.json) | Copy the anchor alone with one child filtered out. | 0 | 0 |
| [Microsoft / Transpose data](https://support.microsoft.com/en-us/excel/transpose-rotate-data-from-rows-to-columns-or-vice-versa) | [ms-pastegrid-axis](ms-pastegrid-axis/scenario.json) | Transpose two visible runs and test which row supplied the second formula by changing its new input. | 15 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-bits](ms-pastegrid-bits/scenario.json) | Copy a formula one ULP above one and the least normal positive binary64 value across a gap. Read the constants and their formula status. | 12 | 0 |
| [Microsoft / Range.PasteSpecial](https://learn.microsoft.com/en-us/office/vba/api/excel.range.pastespecial) | [ms-pastegrid-blank](ms-pastegrid-blank/scenario.json) | Paste an empty string, a genuinely blank cell and an error into occupied cells. Test which row clears the target. | 4 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-block](ms-pastegrid-block/scenario.json) | Keep the same two-row output length but copy one contiguous run. Edit its first input. | 18 | 0 |
| [DNA Calc / CopySnapshot transpose checks at 727c338](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/copy.rs#L714-L746) | [ms-pastegrid-child-axis](ms-pastegrid-child-axis/scenario.json) | Transpose only the children of the same filtered spill. | 0 | 0 |
| [Microsoft / Range.PasteSpecial](https://learn.microsoft.com/en-us/office/vba/api/excel.range.pastespecial) | [ms-pastegrid-children](ms-pastegrid-children/scenario.json) | Paste values from the two children when the first one is filtered out. | 4 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-column](ms-pastegrid-column/scenario.json) | Copy one column with a gap, change the cell to its left, then copy a contiguous visible pair. | 32 | 0 |
| [ASAP Utilities / Problem with copying filtered data in Excel 2007](https://www.asap-utilities.com/blog/problem-with-copying-filtered-data-in-excel-2007-workaround/) | [ms-pastegrid-distant](ms-pastegrid-distant/scenario.json) | Filter A1:B4, hide row 7 below the list, paste D6:D8 and repeat after showing row 7. | 2 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-empty](ms-pastegrid-empty/scenario.json) | Reject every row and check whether Copy still transfers the formulas. | 0 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-equal](ms-pastegrid-equal/scenario.json) | Keep the first two pasted pairs numerically identical and check formula identity, then edit the destination. | 28 | 0 |
| [Microsoft / Copy visible cells only](https://support.microsoft.com/en-us/excel/copy-visible-cells-only) | [ms-pastegrid-hidden](ms-pastegrid-hidden/scenario.json) | Copy just the formula in the rejected row and edit its relocated input. | 0 | 0 |
| [Microsoft / Copy visible cells only](https://support.microsoft.com/en-us/excel/copy-visible-cells-only) | [ms-pastegrid-hide](ms-pastegrid-hide/scenario.json) | Hide the middle row by hand and paste all three values over a formula. | 0 | 0 |
| [DNA Calc / Scenario paste path at 727c338](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L430-L450) | [ms-pastegrid-partial-copy](ms-pastegrid-partial-copy/scenario.json) | Copy directly after refreshing only C2. Calculate the readers separately before recalculating the workbook. | 39 | 0 |
| [DNA Calc / Scenario paste path at 727c338](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L430-L450) | [ms-pastegrid-partial-transpose](ms-pastegrid-partial-transpose/scenario.json) | Transpose after refreshing only C2. Calculate the readers separately before recalculating the workbook. | 20 | 0 |
| [DNA Calc / Scenario paste path at 727c338](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/workbook-cases/src/scenario/edits.rs#L430-L450) | [ms-pastegrid-partial-values](ms-pastegrid-partial-values/scenario.json) | Paste values after refreshing only C2. Calculate the readers separately before recalculating the workbook. | 12 | 0 |
| [Microsoft / AutoFilter.ApplyFilter](https://learn.microsoft.com/en-us/office/vba/api/excel.autofilter.applyfilter) | [ms-pastegrid-reapply](ms-pastegrid-reapply/scenario.json) | Change a rejected key, paste before and after applying the same criterion again. | 2 | 0 |
| [DNA Calc / CopySnapshot transpose checks at 727c338](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-host/src/copy.rs#L714-L746) | [ms-pastegrid-rotate](ms-pastegrid-rotate/scenario.json) | Transpose a spill with a gap and measure the resulting dimensions. | 0 | 28 |
| [Microsoft / Transpose data](https://support.microsoft.com/en-us/excel/transpose-rotate-data-from-rows-to-columns-or-vice-versa) | [ms-pastegrid-running](ms-pastegrid-running/scenario.json) | Transpose a running total across a gap. Change the value just left of the output to detect which fixed endpoint was used. | 15 | 0 |
| [Microsoft / AutoFilter.ApplyFilter](https://learn.microsoft.com/en-us/office/vba/api/excel.autofilter.applyfilter) | [ms-pastegrid-show](ms-pastegrid-show/scenario.json) | Show a rejected row before the first paste and reapply the filter before the second. | 4 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-split](ms-pastegrid-split/scenario.json) | Copy two visible runs, edit the first pasted input and check whether its neighbour still depends on it. | 20 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-pastegrid-split-spill](ms-pastegrid-split-spill/scenario.json) | Copy a filtered spill and test for a second live anchor. | 24 | 0 |
| [Microsoft / Copy visible cells only](https://support.microsoft.com/en-us/excel/copy-visible-cells-only) | [ms-pastegrid-tail](ms-pastegrid-tail/scenario.json) | Paste values over a formula, edit its input, remove the filter and paste again. | 9 | 0 |
| [Microsoft / Copy visible cells only](https://support.microsoft.com/en-us/excel/copy-visible-cells-only) | [ms-pastegrid-target](ms-pastegrid-target/scenario.json) | Paste consecutive values down through an excluded row and total the destination before and after removing the filter. | 0 | 0 |

### Reading a spill while its edges move

**When one range calculation misses new cells**

[Charles Williams](https://www.decisionmodels.com/calcsecretsh.htm) describes a row-by-row pass followed by dependency resolution in Range.Calculate. [Microsoft](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) distinguishes that method from CalculateRowMajorOrder, which ignores dependencies. The [DNA Calc ordering code](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L6414-L6447) checks references against the producer and the area it fills. We tested references that first meet a spill during the requested calculation.

* [New rows](ms-spillturn-newrows/scenario.json) starts with A1 equal to 1, `D3=SEQUENCE(A1,1,10)` and `H1=SUM(D4:D5)`. Switch to manual, set A1 to 3 and calculate D1:H5. At step 3 both engines show 11 and 12 in D4:D5. Excel still has 0 in H1. DNA Calc has 23. Repeating exactly the same request at step 4 gives 23 in both. Calculating the sheet on the next growth also gives 23 in both.
* [Scope](ms-spillturn-scope/scenario.json) changes the bottom row of the target. With D1:H3 both engines give 23 even though the new cells are outside the target. With D1:H4 or D1:H5 Excel gives zero on the first request at steps 7 and 11 respectively. Ordinary calculation restores agreement.
* [Point references](ms-spillturn-point/scenario.json) compares `SUM(D5:D5)` with `=D5`. At step 3 Excel gives 0 and 12 respectively. DNA Calc gives 12 twice. In Excel `SUM(D4,D5)` gives 23 while `SUM(D4:D5)` on either side gives 0. [Row order](ms-spillturn-roworder/scenario.json) shows the difference in H1 at step 3. Under row-major calculation at step 8 both engines agree on 0, 0, 23 from top to bottom.
* [Shared row](ms-spillturn-shared/scenario.json) begins with D4 already occupied. At step 3 `SUM(D5:D6)` gives zero versus 12. The next formula includes D4, and both engines return 23. Repeating the first sum to its right now gives 12 in both.
* [Reshape](ms-spillturn-reshape/scenario.json) changes three rows by two columns into two rows by three columns. A sum above D3 misses the incoming column at step 3, giving 0 versus 27. Another sum on the anchor row gives 27 in both. The outgoing row and the total of D3# also agree. [TAKE](ms-spillturn-frozen/scenario.json) keeps all four shared cells unchanged and still produces the difference at step 5.
* [A neighbouring formula](ms-spillturn-neighbour/scenario.json) puts `SUM(D3#)` between two copies of `SUM(F3:F4)`. At step 3 Excel gives 0, 75, 27 in order. DNA Calc gives 27, 75, 27. [A name](ms-spillturn-named/scenario.json) reproduces the missed sum. Including `0*D3` in the reader restores agreement.
* [Other readers](ms-spillturn-readers/scenario.json) see the same boundary at step 3. Excel counts two blanks and returns the XLOOKUP fallback of 42. DNA Calc counts none and finds 15. [Chain](ms-spillturn-chain/scenario.json) uses the count to size another spill. At step 3 Excel returns just 1 while DNA Calc returns 1, 2, 3. Calculating the sum alone at step 4 leaves it at 1 versus 6. Calculating the second anchor and then its sum brings both to 6 at step 6.

**Growing into a cell that the spill reads**

[Microsoft](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) describes direct and indirect circular references. The [DNA Calc implementation](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) discusses when an array retains earlier values. Here the formula starts outside a cycle. An edit to the row count creates one. Iteration stays off.

* [One reader](ms-spillturn-one/scenario.json) starts with A1 equal to 1, `B1=SEQUENCE(A1,1,10+B2)` and `D1=B2`. Set A1 to 2. Both engines show 11 in B2. Excel still shows 0 in D1 while DNA Calc shows 11. Even a full rebuild at step 4 leaves those results. Set A1 back to 1 at step 5. Excel keeps B2 at 11 while DNA Calc clears it.
* In [guard](ms-spillturn-guard/scenario.json) an IF reads B2 only while the formula requests two rows. At step 1 Excel's ISBLANK reader reports TRUE and the spill sum is 10 versus FALSE and 21. Step 4 turns off the reference and both shrink. [Outside](ms-spillturn-outside/scenario.json) reads B3 instead, so the new spill stops one row short of its input. All eight readers agree.
* [Held](ms-spillturn-held/scenario.json) also changes the starting value. B1:B2 now show 12 and 13. The formula reading B1 still gives 11 in Excel versus 12 in DNA Calc. Even after requesting one row and rebuilding, Excel still displays 12 and 13. Removing the reference at step 5 restores agreement.
* [Rotate](ms-spillturn-rotate/scenario.json) grows from two rows by three columns to three rows by two columns. Both spills reach E5. In Excel the reader of the vacated F4 updates to zero, the reader of E4 stays at 14 even though E4 is now 13, and the reader of E5 stays at zero although E5 is 15. DNA Calc gives 0, 13 and 15. [Move](ms-spillturn-move/scenario.json) changes the starting value too. At step 1 the spill sum is 87 versus 93.
* [Dynamic references](ms-spillturn-dynamic/scenario.json) compares three spills on the same sheet. At step 1 only the direct reference leaves Excel's readers at 0 and two rows. With either INDIRECT or OFFSET the readers show 15 and three rows in both engines. [Address](ms-spillturn-address/scenario.json) leaves INDIRECT active during the shrink. The engines agree when B2 appears at step 1. Excel keeps B2 and its readers at step 2 while DNA Calc shrinks to one row. Removing INDIRECT at step 5 restores agreement.
* [Persist](ms-spillturn-persist/scenario.json) multiplies E5 by zero. The step 1 reader differences remain. At step 2 DNA Calc returns to D3:F4, but Excel retains D3:E5 through a rebuild. Writing zero into E5 at step 6 restores agreement. In [break](ms-spillturn-break/scenario.json) the second cell shows 11 after the requested shrink in Excel. Writing the same number there at step 4 makes it a constant and both engines give 21 in B1.
* [Refresh](ms-spillturn-refresh/scenario.json) reproduces the difference at step 1. Calculating the anchor and readers together at step 3 leaves Excel's sum at 10 versus 21. Calculating only the readers at step 4 brings it to 21. In [rewrite](ms-spillturn-rewrite/scenario.json), re-entering the same `=B2` at step 3 brings that reader alone up to date. The other readers catch up when calculated separately.
* [Sheet](ms-spillturn-sheet/scenario.json) and [target](ms-spillturn-target/scenario.json) switch to manual mode before the resize. At step 3, calculating the sheet or the rectangle leaves the E5 reader at 0 versus 15. Calculating just the readers restores agreement at step 4. On the second growth, the engines agree under application calculation in the first workbook and row-major calculation in the second.

**When the cycle passes through a helper**

[Via](ms-spillturn-via/scenario.json) changes the input to `B1=SEQUENCE(A1,1,10+C1)`, with `C1=B2`. At step 1 Excel displays 10 and 11 with C1 still at zero. DNA Calc refuses B1 and C1, reporting that dependencies or spill placement did not stabilize. At step 4 requesting one row gets past the refusal but the engines still differ on the spill extent. Moving C1's reference to B3 at step 6 restores agreement.

[Helper](ms-spillturn-helper/scenario.json) puts the IF in C1. Growth produces refusals at steps 1 and 3. The intervening shrink restores agreement. In [path](ms-spillturn-path/scenario.json), calculating B1 and then C1:D1 separately avoids the refusal. At step 4 both engines show 11 in C1 and 21 in D1. All readings in this control agree.

The 14 refused formula readings come from those two helper cases, including repeat calculations and dependents. The comparison counts 50 differing spill cells separately. An anchor can be marked as mismatched when only the spill extent or a child differs. All formula texts agreed.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-spillturn-address --case ms-spillturn-break --case ms-spillturn-chain --case ms-spillturn-dynamic --case ms-spillturn-frozen --case ms-spillturn-guard --case ms-spillturn-held --case ms-spillturn-helper --case ms-spillturn-move --case ms-spillturn-named --case ms-spillturn-neighbour --case ms-spillturn-newrows --case ms-spillturn-one --case ms-spillturn-outside --case ms-spillturn-path --case ms-spillturn-persist --case ms-spillturn-point --case ms-spillturn-readers --case ms-spillturn-refresh --case ms-spillturn-reshape --case ms-spillturn-rewrite --case ms-spillturn-rotate --case ms-spillturn-roworder --case ms-spillturn-scope --case ms-spillturn-shared --case ms-spillturn-sheet --case ms-spillturn-target --case ms-spillturn-via --out target/spillturn
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 28 workbooks and 273 states. Of 1,583 formula readings, 1,344 matched and 225 differed. DNA Calc refused 14 readings. A fresh Excel session reproduced all 273 states in 28 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-address](ms-spillturn-address/scenario.json) | Keep the reference active through INDIRECT. Read the child before and after asking for one row again. | 12 | 0 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-break](ms-spillturn-break/scenario.json) | After requesting one row again, put the displayed value in B2 and clear it. Grow again and remove the reference. | 16 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-spillturn-chain](ms-spillturn-chain/scenario.json) | Size a second spill from the new column. Recalculate the sum of the second spill before and after refreshing its anchor. | 5 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-dynamic](ms-spillturn-dynamic/scenario.json) | Place direct, INDIRECT and OFFSET references to the same relative corner in three separate arrays. | 8 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-spillturn-frozen](ms-spillturn-frozen/scenario.json) | Keep every shared value unchanged with TAKE. Compare the outgoing and incoming sums under ordinary and row-major calculation. | 4 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-guard](ms-spillturn-guard/scenario.json) | Read B2 only when the array has two rows. Compare direct values, ISBLANK, an index, two sums and the row count. | 21 | 0 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-held](ms-spillturn-held/scenario.json) | Change the start value as the second row appears. Request the old height again and test whether rebuilding removes the child. | 11 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-helper](ms-spillturn-helper/scenario.json) | Put the condition in the helper. Request one row to turn off the reference and then restore the second row. | 0 | 6 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-move](ms-spillturn-move/scenario.json) | Change the start value as well as the dimensions. Read the anchor, its sum and the number of rows during the cycle. | 20 | 0 |
| [DNA Calc / Ordering readers in range calculation at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L6414-L6447) | [ms-spillturn-named](ms-spillturn-named/scenario.json) | Use a named range for the new column. Add a reference to the anchor multiplied by zero. | 1 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-spillturn-neighbour](ms-spillturn-neighbour/scenario.json) | Put a reader of D3# between identical sums. Also give a sum an explicit dependency on D3. | 1 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) | [ms-spillturn-newrows](ms-spillturn-newrows/scenario.json) | Grow a single value to three rows. Repeat the same range calculation and compare with calculating the sheet. | 1 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-one](ms-spillturn-one/scenario.json) | Grow B1 into B2, the cell it already reads. Compare B2 with a single direct reader and ask for one row again. | 7 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-outside](ms-spillturn-outside/scenario.json) | Move the reference one row beyond the new spill while keeping all eight readers. | 0 | 0 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-path](ms-spillturn-path/scenario.json) | Calculate a spill and the helper that feeds it in separate requests before ordinary calculation. | 0 | 0 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-persist](ms-spillturn-persist/scenario.json) | Keep the reference active even when multiplied by zero. Request the previous shape, rebuild, and then overwrite and clear the corner. | 13 | 0 |
| [DNA Calc / Ordering readers in range calculation at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L6414-L6447) | [ms-spillturn-point](ms-spillturn-point/scenario.json) | Compare a one-cell range with two individual references. Repeat the same sum on the other side of the individual references. | 3 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) | [ms-spillturn-readers](ms-spillturn-readers/scenario.json) | Check whether the new column reaches a subtotal, a blank count, a lookup and several aggregates during the same calculation. | 8 | 0 |
| [Microsoft / Worksheet and workbook calculation](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) | [ms-spillturn-refresh](ms-spillturn-refresh/scenario.json) | Request the anchor and its readers together, then just the readers. Compare the two results with a new formula without the cycle. | 13 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-spillturn-reshape](ms-spillturn-reshape/scenario.json) | Switch a six-cell array between tall and wide. Compare readers of the arriving and departing cells with the entire spill. | 1 | 0 |
| [DNA Calc / Holding a previous spill at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L7637-L7663) | [ms-spillturn-rewrite](ms-spillturn-rewrite/scenario.json) | Re-enter the unchanged reader in manual mode. Recalculate its neighbours without changing the spill formula. | 44 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-rotate](ms-spillturn-rotate/scenario.json) | Read a new corner through IF. Track the cells that disappear, those that stay in both shapes and the new bottom row. | 20 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-spillturn-roworder](ms-spillturn-roworder/scenario.json) | Calculate three readers and the anchor in one rectangle. Compare ordinary range calculation and row-major calculation. | 1 | 0 |
| [Microsoft / Range.Calculate](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) | [ms-spillturn-scope](ms-spillturn-scope/scenario.json) | End the calculation at the anchor, the first new cell or the last new cell. Reset the height between trials. | 3 | 0 |
| [DNA Calc / Ordering readers in range calculation at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L6414-L6447) | [ms-spillturn-shared](ms-spillturn-shared/scenario.json) | Start with two rows. Include just the new row or also a cell that was already part of the spill. | 1 | 0 |
| [Microsoft / Worksheet and workbook calculation](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) | [ms-spillturn-sheet](ms-spillturn-sheet/scenario.json) | Compare a sheet calculation with an application calculation after the spill grows into its own input. | 5 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-spillturn-target](ms-spillturn-target/scenario.json) | Calculate the spill and its readers together, then just the readers. Repeat the growth using row-major calculation. | 5 | 0 |
| [Microsoft / Circular references](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) | [ms-spillturn-via](ms-spillturn-via/scenario.json) | Route the new child through C1. Test ordinary calculation, a rebuild, shrinking and moving the helper reference away. | 1 | 8 |

### When a blank changes the multiple and overflow changes the count

**A reference, an empty array element and zero**

[Exceljet](https://exceljet.net/articles/why-some-excel-functions-wont-spill) shows how unary plus makes Excel evaluate a range before passing it to a function. We tried it with a single blank. In the [GCD and LCM reader](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L522-L563), DNA Calc counts an empty item as zero when there is more than one cell. The experiments below distinguish the size of an input from how a formula obtained it.

* [Unary plus](ms-countgrid-plus/scenario.json) starts with 4. Clear A1 at step 1. Both engines give 6 for `LCM(6,A1)` and 0 for `LCM(6,A1+0)`. With `LCM(6,+A1)`, Excel gives 0 and DNA Calc gives 6. With `GCD(+A1)` Excel gives 0 and DNA Calc gives `#VALUE!`. Both report that `+A1` is blank and is no longer a reference. Empty text and numeric zero restore agreement.
* In [stack](ms-countgrid-stack/scenario.json) the same edit changes the result for a single stacked item. Putting two items in the stack or reading the result through B1 or B1# restores agreement. [Boundary](ms-countgrid-limit/scenario.json) shows what the skipped blank can cost. At step 1 Excel returns zero while DNA Calc returns exactly `2^53`. At step 2 DNA Calc gives `#NUM!` instead. When one operand itself exceeds `2^53`, both give `#NUM!` even with an explicit zero.
* [INDEX](ms-countgrid-index/scenario.json) selects the cleared A1 at step 1. The row number `1` gives a reference and both multiples are 6. With `{1}` the multiples are 0 versus 6. [TAKE](ms-countgrid-take/scenario.json) narrows a range and a stack to one row at step 1. Only the stack gives the split in TAKE. Selecting the last row or both rows restores agreement.
* [FILTER](ms-countgrid-filter/scenario.json) starts with two qualifying rows. At step 1 the blank is the only remaining item. Excel returns zero and DNA Calc returns 6 for the multiple. A separate FILTER result read through E1# gives zero in both. At step 2 no row qualifies and both engines take the explicit zero fallback. In [UNIQUE](ms-countgrid-unique/scenario.json) the single-cell SORT already differs on open. UNIQUE collapses two blanks into one at step 1. Sorting the two blanks keeps both and restores agreement. [MAP](ms-countgrid-reduce/scenario.json) tests a one-row identity function against explicit addition of zero.
* [Manual calculation](ms-countgrid-manual/scenario.json) clears A1 and calculates the readers first. The difference starts when B1 is calculated at step 4. Excel returns zero for `LCM(6,TOCOL(A1))` while DNA Calc returns 6. Recalculating the sequence and then its sum produces -1 versus 3 at step 6. The separate TOCOL cell and its reader agree after sheet calculation. Entering zero and calculating restores agreement.

**A blank passed through another function**

* [The unary plus test with VSTACK](ms-countgrid-wrap/scenario.json) starts with 4 above 3. Clearing A1 at step 1 turns `VSTACK(+A1,3)` into a single `#VALUE!` in Excel. DNA Calc still spills zero and 3. The sum with an error fallback is 17 versus 3, and MULTINOMIAL gives `#VALUE!` versus 1. Removing the plus or using `A1+0` restores agreement in LCM.
* Microsoft describes empty inputs to [IFERROR](https://support.microsoft.com/en-us/excel/functions/iferror-function) and [IFNA](https://support.microsoft.com/en-us/excel/functions/ifna-function). In [fallback](ms-countgrid-fallback/scenario.json) step 1, Excel gives zero for `LCM(6,IFERROR(A1,0))` and `#VALUE!` when VSTACK wraps that IFERROR. DNA Calc gives 6 in both. [Alternate](ms-countgrid-alternate/scenario.json) clears the selected IFNA fallback. At step 1 a direct SUM returns zero in both. Putting TAKE, TOCOL or MAP between the calls gives `#VALUE!` versus zero. SORT and explicit addition of zero agree.

**When MULTINOMIAL returns zero**

[Microsoft](https://support.microsoft.com/en-us/excel/functions/multinomial-function) describes a ratio of factorials. [Excelversity](https://excelversity.com/functions/multinomial/) illustrates it with repeated letters. The ordinary counts we tried agreed, including the example with LEVEL. We then tested how the [numeric checks](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L290-L320) and [order of the counts](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/multinomial.rs#L5-L30) affect results after a calculation exceeds the numeric range.

In the examples below, Z denotes the result of `ROUND(A1*8E307,-308)` after setting A1 to 2. Excel records the bits `7ff1ccf385ebc8a0` for this overflow. Each test produces it by calculation after opening.

* [Inline](ms-countgrid-inline/scenario.json) needs no cell holding Z. At step 1 Excel returns numeric zero for `MULTINOMIAL(2,ROUND(A1*8E307,-308))` where DNA Calc returns `#NUM!`. IFERROR returns 0 versus 42. A large finite count, SQRT of -1, ordinary multiplication overflow and the opposite sign all give `#NUM!` in both engines.
* [First count](ms-countgrid-first/scenario.json) shows the first difference at step 1 for `MULTINOMIAL(1,2,Z)`. With only one count before Z, 1.9 still yields `#NUM!` in both. At step 3, changing it to 2 gives zero versus `#NUM!`. The difference persists at 170 and disappears at 171.
* [Last count](ms-countgrid-last/scenario.json) also starts with a difference at step 1 when Z comes last. With Z first, Excel returns `#NUM!` at 3, then zero at 4. At 28, 29 and 30 the results are zero, `#NUM!` and zero. DNA Calc gives `#NUM!` throughout.
* The [survey](ms-countgrid-survey/scenario.json) checks every integer k from 0 to 170. At step 1 Excel returns zero for `MULTINOMIAL(Z,k)` in precisely the 80 rows where the recorded binary64 value of `MULTINOMIAL(k)` is below 1. With Z last, Excel gives zero for all 169 counts from 2 through 170. DNA Calc gives `#NUM!` in both orders. The one-group results agree bit for bit.
* [Split](ms-countgrid-split/scenario.json) gives zero versus `#NUM!` for `2,Z,169` and `2,Z,170` at step 1. Both give `#NUM!` for `2,169,Z` and `2,Z,171`. In [order](ms-countgrid-order/scenario.json), A2:B3 contains 2 and Z above 3 and 4. At step 1 the rectangle gives `#NUM!` in both. Transposing it gives zero in Excel and `#NUM!` in DNA Calc, as does supplying the two columns separately.
* [Held results](ms-countgrid-held/scenario.json) isolates the first difference at step 5 when C1 recalculates. Recalculating the fallback at step 6 produces zero versus 42. After sheet calculation at step 7 the dependent sequence sums to 1 versus 6. Adding zero to Z or multiplying it by one before passing it to MULTINOMIAL restores agreement. A real worksheet error also restores agreement at step 9.

**Refusals**

In [sign](ms-countgrid-sign/scenario.json) step 1, Excel returns zero for `MULTINOMIAL(2,-B1)` with B1 holding Z. DNA Calc refuses the call. Moving the negation to its own cell makes DNA Calc return `#NUM!` while Excel still gives zero. Applying the sign before ROUND gives `#NUM!` in both. [Mixed](ms-countgrid-mixed/scenario.json) passes both B1 and -B1 in either order. Both calls are refused at steps 1 and 2. Six readings were refused directly (`FunctionId(100.40)`) and two IFERROR readings lacked an input. Setting A1 back to zero restores agreement.

The comparison separately counted 262 differing spill cells, including 249 in the survey. A spill difference can mark a formula as mismatched even if both anchor values agree. All formula texts agreed.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-countgrid-alternate --case ms-countgrid-fallback --case ms-countgrid-filter --case ms-countgrid-first --case ms-countgrid-held --case ms-countgrid-index --case ms-countgrid-inline --case ms-countgrid-last --case ms-countgrid-limit --case ms-countgrid-manual --case ms-countgrid-mixed --case ms-countgrid-order --case ms-countgrid-plus --case ms-countgrid-reduce --case ms-countgrid-sign --case ms-countgrid-split --case ms-countgrid-stack --case ms-countgrid-survey --case ms-countgrid-take --case ms-countgrid-unique --case ms-countgrid-wrap --out target/countgrid
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 21 workbooks and 167 states. Of 1,376 formula readings, 1,204 matched and 164 differed. DNA Calc refused 8 readings. A fresh Excel session reproduced all 167 states in 21 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-countgrid-alternate](ms-countgrid-alternate/scenario.json) | Select an empty fallback with IFNA and compare passing it through TAKE, TOCOL, MAP or SORT before summing. | 7 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-countgrid-fallback](ms-countgrid-fallback/scenario.json) | Compare a cleared primary argument with an error handled by IFERROR. Contrast a direct call with stacking its result. | 5 | 0 |
| [Microsoft / FILTER function](https://support.microsoft.com/en-us/excel/functions/filter-function) | [ms-countgrid-filter](ms-countgrid-filter/scenario.json) | Keep one blank row in a filtered schedule. Change the second flag, then compare an empty result and an explicit zero fallback. | 4 | 0 |
| [Microsoft / MULTINOMIAL function](https://support.microsoft.com/en-us/excel/functions/multinomial-function) | [ms-countgrid-first](ms-countgrid-first/scenario.json) | Move a count from one to two, through a fraction and up to the factorial limit. Reverse the arguments. | 12 | 0 |
| [DNA Calc / MULTINOMIAL count checks at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L290-L320) | [ms-countgrid-held](ms-countgrid-held/scenario.json) | Recalculate a rounded count, MULTINOMIAL and the fallback separately. Compare an overflow with addition of zero and a real worksheet error. | 15 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-countgrid-index](ms-countgrid-index/scenario.json) | Use 1 and {1} to select the same blank cell. Compare INDEX before and after making an array. | 2 | 0 |
| [Microsoft / ROUND function](https://support.microsoft.com/en-us/excel/functions/round-function) | [ms-countgrid-inline](ms-countgrid-inline/scenario.json) | Round a finite count beyond the numeric range inside MULTINOMIAL. Compare a real error, the opposite sign and an ordinary large number. | 4 | 0 |
| [DNA Calc / MULTINOMIAL denominator order at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/multinomial.rs#L5-L30) | [ms-countgrid-last](ms-countgrid-last/scenario.json) | Put the overflow first. Compare counts of three and four and the values immediately around the switch at 29. | 11 | 0 |
| [DNA Calc / Empty cells in GCD and LCM at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L522-L563) | [ms-countgrid-limit](ms-countgrid-limit/scenario.json) | Let a blank determine whether a large LCM produces zero, a number at the binary64 integer boundary or an error. | 4 | 0 |
| [Microsoft / TOCOL function](https://support.microsoft.com/en-us/excel/functions/tocol-function) | [ms-countgrid-manual](ms-countgrid-manual/scenario.json) | Clear a count in manual mode. Calculate the dependent sequence, its precedent and its readers separately. Restore zero and repeat. | 19 | 0 |
| [DNA Calc / MULTINOMIAL count checks at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L290-L320) | [ms-countgrid-mixed](ms-countgrid-mixed/scenario.json) | Use the overflow with its own negation in one argument list, then compare two references and a single negative input. | 1 | 4 |
| [DNA Calc / MULTINOMIAL denominator order at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/multinomial.rs#L5-L30) | [ms-countgrid-order](ms-countgrid-order/scenario.json) | Switch the order inside ranges and stacks. Compare a row scan with a column scan when the overflow moves across two finite counts. | 29 | 0 |
| [Dave Bruns / Why some Excel functions won’t spill](https://exceljet.net/articles/why-some-excel-functions-wont-spill) | [ms-countgrid-plus](ms-countgrid-plus/scenario.json) | Clear the sole count. Compare a direct reference, a unary plus, double negation and addition of zero. | 3 | 0 |
| [Microsoft / MAP function](https://support.microsoft.com/en-us/excel/functions/map-function) | [ms-countgrid-reduce](ms-countgrid-reduce/scenario.json) | Compare a direct blank, an identity MAP, and returning the result from a LAMBDA. Increase the array size. | 6 | 0 |
| [DNA Calc / MULTINOMIAL count checks at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/math.rs#L290-L320) | [ms-countgrid-sign](ms-countgrid-sign/scenario.json) | Negate the count before or after rounding. Compare ABS and a stored negation. Change the sign of the input and recover. | 6 | 4 |
| [DNA Calc / MULTINOMIAL denominator order at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/multinomial.rs#L5-L30) | [ms-countgrid-split](ms-countgrid-split/scenario.json) | Move the overflow between group counts. Vary the two partial totals across 170 and compare equal totals in a different order. | 5 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-countgrid-stack](ms-countgrid-stack/scenario.json) | Compare one empty item with two, then compare an inline call with its result in B1 and its spill reference. | 8 | 0 |
| [Microsoft / MAP function](https://support.microsoft.com/en-us/excel/functions/map-function) | [ms-countgrid-survey](ms-countgrid-survey/scenario.json) | Compare the one-group result for every integer from zero through 170 with the corresponding results after overflow, in both argument orders. | 5 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-countgrid-take](ms-countgrid-take/scenario.json) | Take one row from a reference and from a stack. Grow both to two rows and select the last row alone. | 2 | 0 |
| [Microsoft / UNIQUE function](https://support.microsoft.com/en-us/excel/functions/unique-function) | [ms-countgrid-unique](ms-countgrid-unique/scenario.json) | Collapse two empty cells to one with UNIQUE. Compare SORT and explicitly converting blanks to zero. | 8 | 0 |
| [Dave Bruns / Why some Excel functions won’t spill](https://exceljet.net/articles/why-some-excel-functions-wont-spill) | [ms-countgrid-wrap](ms-countgrid-wrap/scenario.json) | Stack a blank after applying unary plus. Test whether a second item survives and whether SUM can read it. | 8 | 0 |

### Missing digit counts and tiny remainders

**Which error reaches the last row?**

[Exceljet](https://exceljet.net/glossary/pairwise-lifting) describes how Excel combines arrays in pairs. The [DNA Calc evaluator](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4480-L4493) checks for an existing error in an earlier argument when a later array runs out. We tested whether an amount that cannot be converted to a number behaves like an existing error.

* [Short range](ms-roundgrid-short/scenario.json) opens with three numbers and two digit counts. Both engines return `#N/A` for the third number. Change A3 to the text `bad` at step 1. The last element of `=ROUNDUP(A1:A3,B1:B2)` and its ROUNDDOWN counterpart now gives `#VALUE!` in Excel and `#N/A` in DNA Calc. ERROR.TYPE returns 3 versus 7. ROUND and TRUNC give `#VALUE!` in both engines. Numeric text restores agreement.
* [Blank](ms-roundgrid-blank/scenario.json) agrees on open. At step 1 a formula returning empty text reproduces the split. An existing division error passes through both engines. Clearing the cell restores the original result. In [expand](ms-roundgrid-expand/scenario.json), putting a real `#N/A` in B3 or adding it with EXPAND produces `#VALUE!` in both. Explicitly converting the amounts with `--` also restores agreement.
* [Fallback](ms-roundgrid-fallback/scenario.json) shows the cost of changing the error. On open, IFNA leaves Excel's `#VALUE!` in place but substitutes 42 in DNA Calc, making the sum 46.8. IFERROR treats both errors alike. [Across](ms-roundgrid-across/scenario.json) moves the difference to the last column. Reversing which argument is shorter restores agreement. [Fixed](ms-roundgrid-fixed/scenario.json) shows the same error in both a fixed array and a dynamic spill.
* [Extent](ms-roundgrid-extent/scenario.json) starts with one digit count that applies to every amount. Growing it to two at step 1 leaves the third amount without a partner. At three counts the engines agree. The same transition occurs with TAKE and a range ending at INDEX.
* In [kind](ms-roundgrid-kind/scenario.json) TRUE agrees. Its spelling as text differs at step 1, a percentage agrees, then `1E999` as text differs. In [grid](ms-roundgrid-grid/scenario.json) only the text column differs on open. The neighbouring division error agrees. [Entry](ms-roundgrid-entry/scenario.json) opens with the error difference. Classic Formula at step 1 intersects both ranges and restores agreement. Formula2 brings the difference back. Turning only the second range sideways gives each amount both digit counts and restores agreement.
* In [manual mode](ms-roundgrid-manual/scenario.json), shortening the places array and calculating only the readers leaves the books in agreement. Calculating D1 at step 4 changes D3 to `#VALUE!` versus `#N/A`. At step 5, the two dependent sequences sum to 1 and 3 respectively. Sheet calculation with a blocked D3 restores agreement. Clearing it and calculating at step 10 brings back the difference. Restoring the third count and calculating at step 12 resolves it.

**MOD near the smallest normal number**

Let M be `2^-1022`. A nonzero binary64 value smaller in magnitude than M is called subnormal. [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) describes Excel's lower limit. We generated the smaller values by calculation after opening and also tested expressions with no separate cell holding the tiny dividend. The [implementation](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L836-L872) suggested testing the divisor's low bits separately.

* In [neighbor](ms-roundgrid-neighbor/scenario.json), the step 1 edit produces a dividend of -M/2. With divisor 4M, both engines return 3.5M. Raise the divisor by one binary64 step and Excel returns `002c000000000002` while DNA Calc returns `#NUM!`. Subtracting one whole divisor from the dividend before MOD gives `#NUM!` in both. [Sign](ms-roundgrid-sign/scenario.json) checks the same effect with a decimal divisor and both signs reversed.
* [Cutoff](ms-roundgrid-cutoff/scenario.json) brackets a change in Excel. At -M/16 the result is below the positive divisor. With a slightly smaller magnitude it is above the divisor. Both engines follow that switch for 4M. For its immediate successor DNA Calc returns `#NUM!` on both sides.
* [Boundary](ms-roundgrid-boundary/scenario.json) distinguishes a refusal from a worksheet error. At step 1, with dividend -M/2 and divisor M, Excel gives `#NUM!` and IFERROR returns 77. DNA Calc refuses evaluation (`FunctionId(6.11)`). Both return M with divisor 1.5M and both give `#NUM!` one step below it. One step above it, Excel gives `0010000000000001` and DNA Calc gives `#NUM!`. In [refusal](ms-roundgrid-refusal/scenario.json) the first row prevents DNA Calc from returning the whole spill, including an exact multiple that evaluates to zero separately.
* In [rounded](ms-roundgrid-rounded/scenario.json), a normal input goes through ROUNDUP, ROUNDDOWN or TRUNC inside MOD. Step 1 changes only the divisor by one binary64 step. Excel returns `0028000000000005` and DNA Calc returns `#NUM!`. ROUND agrees. No saved subnormal input is needed.
* [Cached](ms-roundgrid-cached/scenario.json) separates this from the [previously observed zero on reopen](ms-reopen-fresh/scenario.json). The XML stores 0 in B1, but D1 and D2 both store about 7.775E-308. Recalculating only the readers at step 2 gives Excel zero through B1 and the original nonzero value inline. After refreshing B1 and then the readers at steps 3 and 4, Excel's two MOD calls agree again while DNA Calc gives `#NUM!` for both. Switching to 4M restores agreement across engines.

The 12 refused formula readings come from the MOD refusal in two workbooks. Five calls were refused directly and seven dependent readings lacked an input. The comparison counted 48 differing spill cells separately. A differing child can mark its formula as mismatched even if the anchor values agree. All formula texts agreed.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-roundgrid-across --case ms-roundgrid-blank --case ms-roundgrid-boundary --case ms-roundgrid-cached --case ms-roundgrid-cutoff --case ms-roundgrid-entry --case ms-roundgrid-expand --case ms-roundgrid-extent --case ms-roundgrid-fallback --case ms-roundgrid-fixed --case ms-roundgrid-grid --case ms-roundgrid-kind --case ms-roundgrid-manual --case ms-roundgrid-neighbor --case ms-roundgrid-refusal --case ms-roundgrid-rounded --case ms-roundgrid-short --case ms-roundgrid-sign --out target/roundgrid
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 18 workbooks and 122 states. Of 860 formula readings, 702 matched and 146 differed. DNA Calc refused 12 readings. A fresh Excel session reproduced all 122 states in 18 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Exceljet / Pairwise lifting](https://exceljet.net/glossary/pairwise-lifting) | [ms-roundgrid-across](ms-roundgrid-across/scenario.json) | Transpose both arguments to move the missing digit count into the last column. Swap the shorter argument and compare. | 8 | 0 |
| [Microsoft / ROUNDUP function](https://support.microsoft.com/en-us/excel/functions/roundup-function) | [ms-roundgrid-blank](ms-roundgrid-blank/scenario.json) | Compare a blank amount, an empty string, a pre-existing division error and a cleared cell when no digit count is available. | 4 | 0 |
| [DNA Calc / MOD with a subnormal dividend at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L772-L804) | [ms-roundgrid-boundary](ms-roundgrid-boundary/scenario.json) | Walk the divisor through the point where the adjusted remainder first reaches the smallest normal number. Compare error handling one step to either side. | 4 | 4 |
| [Microsoft / Floating-point arithmetic, denormalized numbers](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-roundgrid-cached](ms-roundgrid-cached/scenario.json) | Read a cached directed rounding and the same expression inline. Recalculate the dependent cells before refreshing the rounded value. | 21 | 0 |
| [DNA Calc / Threshold for a small remainder at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L836-L872) | [ms-roundgrid-cutoff](ms-roundgrid-cutoff/scenario.json) | Move just below the magnitude where the small dividend switches the direction of the adjustment. Use an exact divisor alongside a nearby one. | 6 | 0 |
| [Microsoft / ROUNDUP function](https://support.microsoft.com/en-us/excel/functions/roundup-function) | [ms-roundgrid-entry](ms-roundgrid-entry/scenario.json) | Enter the short pair through classic Formula and Formula2. Turn the second range sideways so that each amount gets both places. | 4 | 0 |
| [Microsoft / EXPAND function](https://support.microsoft.com/en-us/excel/functions/expand-function) | [ms-roundgrid-expand](ms-roundgrid-expand/scenario.json) | Give the missing position an explicit error with EXPAND or a cell. Compare text coercion before the rounding call. | 4 | 0 |
| [Microsoft / ROUNDDOWN function](https://support.microsoft.com/en-us/excel/functions/rounddown-function) | [ms-roundgrid-extent](ms-roundgrid-extent/scenario.json) | Grow one digit count into two and then three. Compare the variable array with the variable reference. | 8 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-roundgrid-fallback](ms-roundgrid-fallback/scenario.json) | Compare inline and spilled values in IFNA and IFERROR. Trace a missing digit count into a sum. | 20 | 0 |
| [DNA Calc / Padding a lifted call at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4480-L4493) | [ms-roundgrid-fixed](ms-roundgrid-fixed/scenario.json) | Compare the last row under FormulaArray and a dynamic formula. Clear and restore an amount whose value cannot be converted. | 12 | 0 |
| [Exceljet / Pairwise lifting](https://exceljet.net/glossary/pairwise-lifting) | [ms-roundgrid-grid](ms-roundgrid-grid/scenario.json) | Round two columns at once. Supply only two rows of places and change the missing row between text and a real error. | 6 | 0 |
| [DNA Calc / Padding a lifted call at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4480-L4493) | [ms-roundgrid-kind](ms-roundgrid-kind/scenario.json) | Compare a Boolean to its spelling and test a percentage and an out-of-range exponent. Use the same input spill in the two directions. | 8 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-roundgrid-manual](ms-roundgrid-manual/scenario.json) | Shorten the digit count array in manual mode. Calculate the anchor and its readers separately, obstruct the last cell, then clear it and restore the length. | 25 | 0 |
| [DNA Calc / Threshold for a small remainder at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L836-L872) | [ms-roundgrid-neighbor](ms-roundgrid-neighbor/scenario.json) | Compare a power-of-two divisor with the next binary64 value. Compare the same tiny dividend and a residue obtained after one division. | 2 | 0 |
| [DNA Calc / MOD with a subnormal dividend at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L772-L804) | [ms-roundgrid-refusal](ms-roundgrid-refusal/scenario.json) | Keep the second dividend an exact multiple. Compare separate evaluation with the same row inside the spill and a fallback. | 0 | 8 |
| [DNA Calc / Initial underflow in directed rounding at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/rounding.rs#L543-L570) | [ms-roundgrid-rounded](ms-roundgrid-rounded/scenario.json) | Start with a normal amount and compare three inline rounding functions with ROUND before taking the remainder. Change the divisor by one step. | 4 | 0 |
| [DNA Calc / Padding a lifted call at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4480-L4493) | [ms-roundgrid-short](ms-roundgrid-short/scenario.json) | Leave one amount without a digit count. Change that amount from a number to invalid text and then numeric text. | 4 | 0 |
| [Microsoft / MOD function](https://support.microsoft.com/en-us/excel/functions/mod-function) | [ms-roundgrid-sign](ms-roundgrid-sign/scenario.json) | Reverse both signs, then one at a time. Compare an inline difference and the same dividend read through a cell. | 6 | 0 |

### Final subtraction in multi-cell arrays

[Microsoft](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) describes Excel compensating for results very close to zero. A [Microsoft Q&A reply](https://learn.microsoft.com/en-us/answers/questions/5039407/ms-excel-2013-a-b-true-or-false) points out that parentheses can change a scalar result. The [DNA Calc evaluator](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4198-L4235) checks for a number or an array with one element. That suggested changing the size of the result while leaving the first subtraction alone.

**One row versus two**

* In [height](ms-arrayzero-height/scenario.json), B1 is `2^52`. Both engines initially return zero for `=SEQUENCE(A2,1,B1+1)-B1`. Set A2 to 2 at step 1. Excel gives two zeros, DNA Calc gives 1 and 2. The scalar control stays zero. Shrink back to one row and the results agree again. All three input integers are exactly representable.
* In [parentheses](ms-arrayzero-parentheses/scenario.json), summing the spill gives 0 versus 3 on open. Putting the subtraction inside SUM gives 3 in both engines. Parentheses around the subtraction or a final `-0` also preserve 1 and 2 in both. [Fixed arrays](ms-arrayzero-fixed/scenario.json) reproduce the difference without a dynamic spill.
* [Threshold](ms-arrayzero-threshold/scenario.json) starts four units below and above `2^52`. With the column on the left, D1 is -4 in both engines but D2 is 0 in Excel and 4 in DNA Calc. With the scalar on the left, Excel returns two zeros. At eight units both engines retain the differences. [Matrix](ms-arrayzero-matrix/scenario.json) tests addition with opposite signs and both operand orders.

**Where the subtraction happens**

* [Hexadecimal identifiers](ms-arrayzero-hex/scenario.json) round trip through BASE and DECIMAL exactly. Subtracting the common starting value gives 0 and 0 versus 1 and 2, both inline and from the decoded spill. The discrepancy is downstream of conversion. [Logical values](ms-arrayzero-logical/scenario.json) give 0 versus 2^-52 on open. An error-handled reciprocal gives 0 versus 2^52.
* In [name](ms-arrayzero-name/scenario.json), growing the named expression to two rows at step 1 gives 0 versus 3 through `SUM(DeltaList)`. The inline version gives 3 in both engines. A [LAMBDA returning an array](ms-arrayzero-lambda/scenario.json) gives the same split on open. MAP evaluates one row at a time and gives two zeros in both. The parenthesized LAMBDA body and LET both retain 1 and 2.
* In [entry](ms-arrayzero-entry/scenario.json), D2 opens at 0 versus 1. Classic Formula at step 1 gives `=@B2:B3-B1` and zero in both. Formula2 at step 2 restores the two-row difference. In [mixed](ms-arrayzero-mixed/scenario.json), D1 is `#N/A` in both engines but D2 and the error-aware sum give 0 versus 2.
* [Manual calculation](ms-arrayzero-scope/scenario.json) starts with a single result. Growing it and calculating only D2 leaves both books in agreement. Calculating D1 at step 4 gives the first difference. At step 5 COUNTIF finds two zeros versus none. The dependent sequence has three cells versus one and sums to 6 versus 1. Sheet calculation with an obstruction at step 8 restores agreement. Clearing it and calculating at step 10 brings the difference back. Returning to one row and calculating at step 12 resolves it.

**Effects on later decisions**

* [Payments](ms-arrayzero-money/scenario.json) open with the same total of zero. Excel gives two zero balances. DNA Calc keeps opposite residuals of magnitude 2^-54. FILTER on the spill gives `clear` versus rows 1 and 2. Filtering on the inline subtraction returns both rows in both engines.
* [Hours](ms-arrayzero-hours/scenario.json) uses noon minus seven hours against a five-hour balance. D1 opens at 0 versus -2^-55 days and the first row reads `ok` versus `early`. In [serial dates](ms-arrayzero-serial/scenario.json) only the second timestamp moves by one binary64 step. Both D1 values are zero. D2 gives 0 versus -2^-37, MOD gives 0 versus nearly a day and SUMIF gives 90584 versus 45292.

The comparison recorded 57 differing spill cells. A differing child can mark its formula as mismatched even when the top-left values agree. All formula texts agreed. Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-arrayzero-entry --case ms-arrayzero-fixed --case ms-arrayzero-height --case ms-arrayzero-hex --case ms-arrayzero-hours --case ms-arrayzero-lambda --case ms-arrayzero-logical --case ms-arrayzero-matrix --case ms-arrayzero-mixed --case ms-arrayzero-money --case ms-arrayzero-name --case ms-arrayzero-parentheses --case ms-arrayzero-scope --case ms-arrayzero-serial --case ms-arrayzero-threshold --out target/arrayzero
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 15 workbooks and 91 states. Of 817 formula readings, 693 matched and 124 differed. A fresh Excel session reproduced all 91 states in 15 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-arrayzero-entry](ms-arrayzero-entry/scenario.json) | Enter the same subtraction in the first input row through Formula, then Formula2. Check whether it spills and read the stored expression. | 4 | 0 |
| [Microsoft / Floating-point arithmetic, Example when a value reaches zero](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-arrayzero-fixed](ms-arrayzero-fixed/scenario.json) | Compare a fixed legacy array, a dynamic spill, a bracketed fixed array and a single-cell calculation. | 20 | 0 |
| [DNA Calc / Near-zero check and one_number at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4198-L4235) | [ms-arrayzero-height](ms-arrayzero-height/scenario.json) | Grow a sequence from one to two rows while keeping the first operands unchanged. Compare the same scalar subtraction. | 2 | 0 |
| [Microsoft / DECIMAL function, precision](https://support.microsoft.com/en-us/excel/functions/decimal-function) | [ms-arrayzero-hex](ms-arrayzero-hex/scenario.json) | Round trip two exact integers through hexadecimal text. Compare subtraction inside the conversion formula with subtraction of its spilled values. | 6 | 0 |
| [Microsoft Q&A / Time arithmetics, subtracting times](https://learn.microsoft.com/en-us/answers/questions/4856240/time-arithmetics-subtracting-times) | [ms-arrayzero-hours](ms-arrayzero-hours/scenario.json) | Test a five-hour balance in opposite directions, read its sign and count rows flagged as early. Switch to an exact half day split. | 3 | 0 |
| [DNA Calc / Near-zero check and one_number at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4198-L4235) | [ms-arrayzero-lambda](ms-arrayzero-lambda/scenario.json) | Pass the whole range to one LAMBDA and the individual values to MAP. Compare a bracketed body and LET. | 8 | 0 |
| [Microsoft / Floating-point arithmetic, Example when a value reaches zero](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-arrayzero-logical](ms-arrayzero-logical/scenario.json) | Subtract a column of logical results from a number one step above one. Compare scalar subtraction and an inverse. | 4 | 0 |
| [DNA Calc / adjust_final_sum at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/lib.rs#L159-L177) | [ms-arrayzero-matrix](ms-arrayzero-matrix/scenario.json) | Add a row of negative operands to a column of positive operands. Compare opposite operand orders across both dimensions. | 3 | 0 |
| [Microsoft / Floating-point arithmetic, Example when a value reaches zero](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-arrayzero-mixed](ms-arrayzero-mixed/scenario.json) | Keep an error in the first row while a small difference in the second row changes. Compare the surviving child and the error-aware total. | 15 | 0 |
| [Microsoft / Floating-point arithmetic, Example when a value reaches zero](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-arrayzero-money](ms-arrayzero-money/scenario.json) | Compare two payment balances to zero using a spilled subtraction, inline arithmetic and direct scalar formulas. Filter the nonzero rows. | 4 | 0 |
| [DNA Calc / Named expressions at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/compile.rs#L2422-L2425) | [ms-arrayzero-name](ms-arrayzero-name/scenario.json) | Read a named subtraction inside SUM and compare it with the same expression written inline. Grow and shrink the name. | 3 | 0 |
| [Microsoft Q&A / MS Excel 2013, A=B, true or false?](https://learn.microsoft.com/en-us/answers/questions/5039407/ms-excel-2013-a-b-true-or-false) | [ms-arrayzero-parentheses](ms-arrayzero-parentheses/scenario.json) | Compare a final subtraction, the same subtraction in parentheses and an extra subtraction of zero. Sum the spill and the inline expression. | 8 | 0 |
| [DNA Calc / Near-zero check and one_number at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L4198-L4235) | [ms-arrayzero-scope](ms-arrayzero-scope/scenario.json) | Grow the result in manual mode. Calculate the future child, then the anchor and finally its readers. Block, reopen and shrink it. | 25 | 0 |
| [Microsoft / Floating-point arithmetic, Example when a value reaches zero](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-arrayzero-serial](ms-arrayzero-serial/scenario.json) | Perturb just the second timestamp by one representable step. Read the fraction of a day and a conditional sum while the anchor stays zero. | 8 | 0 |
| [DNA Calc / adjust_final_sum at 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/lib.rs#L159-L177) | [ms-arrayzero-threshold](ms-arrayzero-threshold/scenario.json) | Move four units below and above a power of two, then exchange the operands. Check each result in a scalar cell. | 11 | 0 |

### Regex replacements, error text and nested arrays

[PCRE2](https://pcre.org/current/doc/html/pcre2api.html) describes an alternative group reference in extended replacement text. [DNA Calc's implementation notes](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/regex/replace.rs#L1-L18) prompted the separate question of when an invalid replacement matters. The following results come from the saved workbooks.

**Replacement text**

* [Number](ms-matchgrid-number/scenario.json) opens with `=REGEXREPLACE(A1,"(a)2","\g<1>")` and A1 set to `a2`. Excel returns `a` and DNA Calc returns `#VALUE!`. Both accept `$1` and `\1`. Removing the match restores agreement. [Occurrence](ms-matchgrid-occurrence/scenario.json) selects the last match by name. An out-of-range occurrence agrees until a case-insensitive match brings it into range. [Escaping](ms-matchgrid-escape/scenario.json) checks the whole match, a leading zero, upper case and a quoted literal.
* In [the replacement spill](ms-matchgrid-replacegrid/scenario.json) the readers still agree at step 3. Calculating D1 at step 4 changes two matches to text in Excel and errors in DNA Calc. The third input stays `4` in both. At step 5 the sum of lengths is 3 versus 1. A blocked spill hides the difference after sheet calculation. Clearing the obstruction and calculating brings it back. Switching to `$1` restores agreement.
* [Branches](ms-matchgrid-branch/scenario.json) isolate a separate failure without backslashes. With `(a)(b)?` matching `a`, the replacement `${2:+$!:N}` gives `N` in Excel and `#VALUE!` in DNA Calc. Replacing `$!` with `$7` restores agreement, while `$<7>` still differs. Matching `ab` selects the malformed token and both return the error. [Fallback](ms-matchgrid-fallback/scenario.json) tests a default, a nested choice and an empty group.

**Reading errors as text**

* [No match](ms-matchgrid-nomatch/scenario.json) gives two errors with ERROR.TYPE 7. For the REGEXEXTRACT error, strict VALUETOTEXT returns `"#N/A"` in Excel and `#N/A` in DNA Calc. LEN reads 6 versus 4. For NA() both give the unquoted form. The concise format and IFNA also agree. [Bad pattern](ms-matchgrid-pattern/scenario.json) shows the same distinction for `#VALUE!` from all three regex functions compared with FIND. [Bad argument](ms-matchgrid-argument/scenario.json) reproduces it with a valid pattern and a bad return mode, group number or case option.
* [Optional group](ms-matchgrid-optional/scenario.json) opens with a missing second capture. Strict ARRAYTOTEXT of the spill yields `{"a","#N/A"}` versus `{"a",#N/A}`. ISNA and IFNA agree on the child. Changing `(b)?` to `(b*)` captures an empty string and restores agreement. Padding with EXPAND gives an unquoted error in both. In [the manual calculation](ms-matchgrid-block/scenario.json), the first text mismatch appears when the readers run at step 5. Blocking and unblocking the second group tests recovery.

**Saved formulas and implicit intersection**

[A report on r/excel](https://www.reddit.com/r/excel/comments/1mfazcw) compares splitting an extraction inline with splitting the value in a cell. We added explicit `@`, changed the return mode and compared saved formulas with fresh entry.

* [Inline](ms-matchgrid-inline/scenario.json) opens with the same split result but different FORMULATEXT in D5. The saved XML for D2 and D3 has identical formula bodies, with only D3 marked as an array. Excel shows `@` before REGEXEXTRACT in D2 alone. DNA Calc omits `@` in both. On switching to all matches at step 1, D2 gives `{"a","b"}` versus `{"a","c"}`. One match at step 2 still gives three fields versus one. The direct spill, the plain array formula and INDEX agree across engines.
* [Width](ms-matchgrid-width/scenario.json) starts with the same text difference. At step 4, calculating D1 alone gives 3 versus 1. At step 5, calculating the dependents gives a three-cell sequence versus one cell and a sum of 6 versus 1. Re-entering D1 with Formula2 at step 8 restores agreement. [Other consumers](ms-matchgrid-consumer/scenario.json) include a second extraction and a sequence that opens as `{1,2,3}` versus `{1,1}`. Formula2 restores the sequence and classic Formula brings the difference back.
* [Constant](ms-matchgrid-constant/scenario.json) needs only a one-element array literal. On open the nested split gives `{"a","b"}` versus `{"a"}`. Formula2 restores the result. The direct spill agrees, though DNA Calc displays `_xlfn.SINGLE` where Excel shows `@`. With [a spill reference](ms-matchgrid-position/scenario.json), E4 under the second field gives `{"c","d"}` in Excel and H4 gives `#VALUE!`. DNA Calc gives `{"a","c"}` in both. Shrinking the spill restores agreement.
* [IFNA and IFERROR](ms-matchgrid-trap/scenario.json) start with a two-column sequence and no input errors. Excel reports width 2 through both functions. DNA Calc inserts `@` before B2# and gives `#VALUE!` through IFNA in H3, 1 through IFNA in C5 and 1 through IFERROR in H4. Direct width and the inline sequence agree. Re-entering H3 through Formula2 restores that cell.
* **One refused formula across six readings.** In [CHOOSE](ms-matchgrid-choice/scenario.json), both display `=SUM(@CHOOSE({1},A1,A1+1))`. Excel returns 2 on open. DNA Calc refuses an array in a single-value context. INDEX and the plain sum agree. Removing the explicit intersection at step 3 restores evaluation and putting it back at step 5 restores the refusal.

The replay also found 70 formula text differences and 11 differing spill cells. These are separate from the formula result counts below. Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-matchgrid-argument --case ms-matchgrid-block --case ms-matchgrid-branch --case ms-matchgrid-choice --case ms-matchgrid-constant --case ms-matchgrid-consumer --case ms-matchgrid-escape --case ms-matchgrid-fallback --case ms-matchgrid-inline --case ms-matchgrid-nomatch --case ms-matchgrid-number --case ms-matchgrid-occurrence --case ms-matchgrid-optional --case ms-matchgrid-pattern --case ms-matchgrid-position --case ms-matchgrid-replacegrid --case ms-matchgrid-trap --case ms-matchgrid-width --out target/matchgrid
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 18 workbooks and 136 states. Of 744 formula readings, 551 matched and 187 differed. DNA Calc refused 6 readings. A fresh Excel session reproduced all 136 states in 18 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / VALUETOTEXT, strict format](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-matchgrid-argument](ms-matchgrid-argument/scenario.json) | Compare a bad mode, a missing replacement group and an invalid sensitivity with a bad search. | 12 | 0 |
| [Leila Gharani, XelPlus / Regex in Excel, spilling results](https://www.xelplus.com/regex-in-excel/) | [ms-matchgrid-block](ms-matchgrid-block/scenario.json) | Leave an optional group unset and calculate its readers separately. Block the group, remove the obstruction and fill the group again. | 10 | 0 |
| [DNA Calc / REGEXREPLACE extended substitution and errors at revision 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/regex/replace.rs#L1-L18) | [ms-matchgrid-branch](ms-matchgrid-branch/scenario.json) | Put a malformed dollar token in the unused branch of a replacement, then select it. Compare an absent group and an invalid escape. | 4 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-matchgrid-choice](ms-matchgrid-choice/scenario.json) | Reduce the array to one CHOOSE index. Compare explicit intersection with INDEX, then enter the plain sum and restore the intersection. | 0 | 6 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-matchgrid-constant](ms-matchgrid-constant/scenario.json) | Remove the extraction entirely and split a one-element array beside a scalar literal. Read the direct spill and the nested split. | 1 | 0 |
| [Microsoft / Translating between Range.Formula and Range.Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-matchgrid-consumer](ms-matchgrid-consumer/scenario.json) | Compare re-extraction and sequence length with a scalar selected by INDEX. Enter the same expression through Formula2 and Formula. | 13 | 0 |
| [PCRE2 project / pcre2api, Creating a new string with substitutions](https://pcre.org/current/doc/html/pcre2api.html) | [ms-matchgrid-escape](ms-matchgrid-escape/scenario.json) | Distinguish a whole match, a numbered capture next to a digit, quoting, case conversion and invalid group names. | 13 | 0 |
| [DNA Calc / REGEXREPLACE extended substitution and errors at revision 727c33869](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/regex/replace.rs#L1-L18) | [ms-matchgrid-fallback](ms-matchgrid-fallback/scenario.json) | Switch a conditional default on and off. Compare an inactive invalid token, an escaped dollar and a nested branch. | 7 | 0 |
| [b_d_t on r/excel / A quirk when REGEXEXTRACT returns a single value](https://www.reddit.com/r/excel/comments/1mfazcw) | [ms-matchgrid-inline](ms-matchgrid-inline/scenario.json) | Switch from the first to all matches, then leave only one match. Read the split directly and inside a second formula. | 8 | 0 |
| [Microsoft / VALUETOTEXT, strict format](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-matchgrid-nomatch](ms-matchgrid-nomatch/scenario.json) | Compare two worksheet errors with code 7 through strict and concise text conversion, then find a match. | 12 | 0 |
| [PCRE2 project / pcre2api, Creating a new string with substitutions](https://pcre.org/current/doc/html/pcre2api.html) | [ms-matchgrid-number](ms-matchgrid-number/scenario.json) | Replace one capture with the same group using three spellings. Remove the match and restore it. | 4 | 0 |
| [Leila Gharani, XelPlus / Regex in Excel, REGEXREPLACE](https://www.xelplus.com/regex-in-excel/) | [ms-matchgrid-occurrence](ms-matchgrid-occurrence/scenario.json) | Select all, last, missing and first matches using a named reference. Change case sensitivity and restore the dollar syntax. | 8 | 0 |
| [Jake Armstrong, Microsoft / Regular expression functions in Excel, REGEXEXTRACT](https://techcommunity.microsoft.com/blog/microsoft365insiderblog/new-regular-expression-regex-functions-in-excel/4226334) | [ms-matchgrid-optional](ms-matchgrid-optional/scenario.json) | Change a missing second capture into an empty match, then a real match. Compare the spill, its two cells and a padded array. | 16 | 0 |
| [Microsoft / VALUETOTEXT, strict format](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-matchgrid-pattern](ms-matchgrid-pattern/scenario.json) | Change a malformed pattern into a miss and then a hit. Compare the three functions with an ordinary value error. | 8 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-matchgrid-position](ms-matchgrid-position/scenario.json) | Intersect the same horizontal spill beside its first field, under its second field and away from both. Reduce it to one match. | 12 | 0 |
| [PCRE2 project / pcre2api, Creating a new string with substitutions](https://pcre.org/current/doc/html/pcre2api.html) | [ms-matchgrid-replacegrid](ms-matchgrid-replacegrid/scenario.json) | Calculate readers before the replacement spill, obstruct one of the matches and repair the template. One input never matches. | 20 | 0 |
| [Microsoft / Translating between Range.Formula and Range.Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-matchgrid-trap](ms-matchgrid-trap/scenario.json) | Compare IFNA and IFERROR on the same horizontal spill without any error in it. Read the width inside and outside the spill columns. | 21 | 0 |
| [b_d_t on r/excel / A quirk when REGEXEXTRACT returns a single value](https://www.reddit.com/r/excel/comments/1mfazcw) | [ms-matchgrid-width](ms-matchgrid-width/scenario.json) | Recalculate the width before and after the dependent sequence, then replace the saved formula through Formula2. | 18 | 0 |

### A missing delimiter can return a function

**Excel can still call the fallback from TEXTBEFORE. DNA Calc has already turned it into `#CALC!`.** Enter `a:b` in A1. Change it to `none` in the [smallest type check](ms-delimgrid-kind/scenario.json). The result of `=TYPE(TEXTBEFORE(A1,":",1,0,0,LAMBDA(n,n)))` changes from 2 to 128 in Excel and from 2 to 16 in DNA Calc.

The [call test](ms-delimgrid-call/scenario.json) shows why the distinction matters. With the delimiter missing and 2 in A2, the following formula gives 5 in Excel. Change A2 to 5 and Excel gives 8. DNA Calc gives `#CALC!` both times.

```excel
=LET(fn,TEXTBEFORE(A1,":",1,0,0,LAMBDA(n,n+A2)),fn(3))
```

Microsoft describes the fallback in [TEXTBEFORE](https://support.microsoft.com/en-us/excel/functions/textbefore-function) and [TEXTAFTER](https://support.microsoft.com/en-us/excel/functions/textafter-function). It also documents [what happens when an uncalled LAMBDA reaches a cell](https://support.microsoft.com/en-us/excel/functions/lambda-function). We tested the intermediate value because [DNA Calc's fallback handling](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/text_format.rs#L510-L522) already produces an error for a function. [TYPE](https://support.microsoft.com/en-us/excel/functions/type-function) identifies 128 as compound data and 16 as an error. The call itself establishes that Excel preserved a function.

#### What gets recalculated?

- [TEXTAFTER](ms-delimgrid-result/scenario.json) gives `#CALC!` in the worksheet cell in both engines. TYPE sees 16 when it reads that cell. When TYPE reads the expression directly it sees 128 in Excel and 16 in DNA Calc. The same distinction reaches IFERROR and ARRAYTOTEXT.
- [Use a workbook name](ms-delimgrid-defined/scenario.json) and change addition to multiplication while the delimiter is absent. Excel goes from 8 to 15. [Choose between a number and a function](ms-delimgrid-switch/scenario.json) to change the type without touching the source string. An [ordinary numeric fallback](ms-delimgrid-number/scenario.json) and [the same function supplied through IFNA](ms-delimgrid-ifna/scenario.json) are controls.
- [Manual mode](ms-delimgrid-manual/scenario.json) separates the calculation of the function from the cell that adds 10 to its result. [Use the result to size a sequence](ms-delimgrid-growth/scenario.json) and a value in the third row obstructs Excel's spill. Clear the cell after the amount changes and Excel spills nine rows totaling 45. DNA Calc stays at one row with a value of 1.

#### What fills the short row?

[TEXTSPLIT](https://support.microsoft.com/en-us/excel/functions/textsplit-function) uses `#N/A` by default to fill short rows. The [implementation of pad_with](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/text_format.rs#L594-L627) suggested comparing the value inside an expression with the value written to the grid.

- [Give TEXTSPLIT a function as padding](ms-delimgrid-padcall/scenario.json). Shorten the second row from `c:d` to `c`. In Excel, INDEX can pass the function at row 2, column 2 to LET, where it still adds 2 to 3. DNA Calc returns `#CALC!`. Compare [the spill and the intermediate result](ms-delimgrid-padgrid/scenario.json). Excel shows `λ` in strict array text before the spill. The worksheet cell itself gives `#CALC!`. The quoting of `#CALC!` in strict text is a separate, previously observed difference. [EXPAND with the same function](ms-delimgrid-expand/scenario.json) is a control.
- [Clear the padding cell](ms-delimgrid-blank/scenario.json). Excel counts zero numbers and ISBLANK sees a blank. DNA Calc counts one number and ISBLANK sees a value. Writing 0 restores agreement. [AVERAGE, MEDIAN and CONCAT](ms-delimgrid-readers/scenario.json) give `#DIV/0!`, `#NUM!` and `abc` in Excel against 0, 0 and `abc0` in DNA Calc. [Compare WRAPROWS and EXPAND](ms-delimgrid-wrap/scenario.json) with the same input. The [overlapping delimiter example](ms-delimgrid-overlap/scenario.json) extends [Exceljet's comma and comma-space example](https://exceljet.net/videos/textsplit-with-multiple-delimiters).
- [TOCOL](https://support.microsoft.com/en-us/excel/functions/tocol-function) can [ignore blanks](ms-delimgrid-tocol/scenario.json). Applied directly to the split it leaves three entries in Excel and four in DNA Calc. Applied to the spill, it sees the zero already written at the bottom right.
- [Omitting the argument](ms-delimgrid-omitted/scenario.json), ending with a comma, and supplying empty text or 0 are four distinct inputs. With a trailing comma, [SUM of the split](ms-delimgrid-reduce/scenario.json) gives `#N/A` in Excel and 0 in DNA Calc when padding is needed. Compare [EXPAND inside SUM and TOCOL](ms-delimgrid-grow/scenario.json).
- [Change the consumer](ms-delimgrid-nested/scenario.json) and the same empty argument gives another result. SUMPRODUCT and SUM over just the lower right cell both give 0 in both engines, while SUM over the entire split differs.
- [Use a union as WRAPROWS padding](ms-delimgrid-union/scenario.json) or [sum a wrapped column in LET](ms-delimgrid-unionlet/scenario.json). The first refusal is at open. Excel counts four entries after ignoring blanks and three after ignoring errors. The LET version of the wrapped sum still triggers an `AreaAsValue` refusal even when all four entries fit and Excel gives 10. The direct sum matches.

#### Which delimiter survives implicit intersection?

The [Formula and Formula2 guide](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) explains the two entry methods. The Excel driver uses `Range.Formula` for `type` and `Range.Formula2` for `formula`. We read back Formula2 and observe the delimiter actually used. The entry method is part of the test.

- [Conditional delimiters](ms-delimgrid-condition/scenario.json) start with `x:y-z` and a choice between two separators. On entry through Formula, Excel places `@` before IF and uses the hyphen. It gives `x:y`. DNA Calc accepts both separators and gives `x`. Choosing just the colon or re-entering through Formula2 makes the extracted text agree.
- [CHOOSE](ms-delimgrid-choose/scenario.json) selects a suffix. [Reverse the delimiters in a name](ms-delimgrid-named/scenario.json) without editing the input. [TEXTSPLIT](ms-delimgrid-column/scenario.json) compares a single answer with a horizontal spill. [Use the delimiters for rows](ms-delimgrid-matrix/scenario.json) to check the other axis. With [a range for padding](ms-delimgrid-padtype/scenario.json), Excel returns the first field on Formula entry while DNA Calc gives `#VALUE!`.
- [Fill down](ms-delimgrid-rows/scenario.json) next to two delimiter cells and past the end. Excel gives `x:y`, `x` and `#VALUE!` in consecutive rows. DNA Calc gives `x` in all three. [An explicit @](ms-delimgrid-direct/scenario.json) controls where the intersection happens. [Refer to the same delimiters as a spill](ms-delimgrid-spillref/scenario.json) to compare them with a direct range and a calculated array. [Manual calculation](ms-delimgrid-hold/scenario.json) tests which length a dependent reads before and after calculating the extraction.
- [A literal array](ms-delimgrid-literal/scenario.json) gives the same extracted text in both engines at open. Only DNA Calc shows an extra `@` before TEXTBEFORE. LEN of the formula text is 25 in Excel and 26 in DNA Calc. The saved workbook stores the literal version as an ordinary formula and the range version as an array formula. Compare [the same list in a range](ms-delimgrid-range/scenario.json) and [a nested call](ms-delimgrid-wrapper/scenario.json).

Across 36 workbooks, 29 showed mismatched results, two had refusals and five matched throughout. All 17 refused readings came from the two union cases. There were also 65 differences in formula text and 13 in spill cells. Counts include repeated readings at different steps. Constants and sheet lists agreed.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-delimgrid-blank --case ms-delimgrid-call --case ms-delimgrid-choose --case ms-delimgrid-column --case ms-delimgrid-condition --case ms-delimgrid-defined --case ms-delimgrid-direct --case ms-delimgrid-expand --case ms-delimgrid-grow --case ms-delimgrid-growth --case ms-delimgrid-hold --case ms-delimgrid-ifna --case ms-delimgrid-kind --case ms-delimgrid-literal --case ms-delimgrid-manual --case ms-delimgrid-matrix --case ms-delimgrid-named --case ms-delimgrid-nested --case ms-delimgrid-number --case ms-delimgrid-omitted --case ms-delimgrid-overlap --case ms-delimgrid-padcall --case ms-delimgrid-padgrid --case ms-delimgrid-padtype --case ms-delimgrid-range --case ms-delimgrid-readers --case ms-delimgrid-reduce --case ms-delimgrid-result --case ms-delimgrid-rows --case ms-delimgrid-spillref --case ms-delimgrid-switch --case ms-delimgrid-tocol --case ms-delimgrid-union --case ms-delimgrid-unionlet --case ms-delimgrid-wrap --case ms-delimgrid-wrapper --out target/delimgrid
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 36 workbooks and 244 states. Of 832 formula readings, 602 matched and 213 differed. DNA Calc refused 17 readings. A fresh Excel session reproduced all 244 states in 36 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / TEXTSPLIT function](https://support.microsoft.com/en-us/excel/functions/textsplit-function) | [ms-delimgrid-blank](ms-delimgrid-blank/scenario.json) | Clear the padding cell, enter zero, then restore equal row widths and the original pad. | 9 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-call](ms-delimgrid-call/scenario.json) | Use the missing delimiter to select an addition function. Apply it and then change the referenced amount. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-choose](ms-delimgrid-choose/scenario.json) | Enter CHOOSE as a delimiter array. Observe the suffix and the length after the separator order changes. | 7 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-column](ms-delimgrid-column/scenario.json) | Enter a split with a conditional column delimiter through Formula. Compare it with a Formula2 entry and obstruct the third column. | 10 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-condition](ms-delimgrid-condition/scenario.json) | Enter an IF that returns two delimiters through Formula, switch to a single delimiter and back, then enter it through Formula2. | 8 | 0 |
| [Microsoft / TEXTAFTER function](https://support.microsoft.com/en-us/excel/functions/textafter-function) | [ms-delimgrid-defined](ms-delimgrid-defined/scenario.json) | Use a workbook name for the function returned by TEXTAFTER. Change the function while the delimiter is absent. | 6 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-delimgrid-direct](ms-delimgrid-direct/scenario.json) | Give the first and second formulas an explicit @ on the delimiter range and edit the source. | 0 | 0 |
| [Microsoft / EXPAND function](https://support.microsoft.com/en-us/excel/functions/expand-function) | [ms-delimgrid-expand](ms-delimgrid-expand/scenario.json) | Use EXPAND to add the same function at the lower right. Apply it and edit a referenced input. | 0 | 0 |
| [Microsoft / EXPAND function](https://support.microsoft.com/en-us/excel/functions/expand-function) | [ms-delimgrid-grow](ms-delimgrid-grow/scenario.json) | Use a trailing comma while expanding a single number. Compare the total, retained rows after ignoring blanks and a blank-cell reference. | 4 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-growth](ms-delimgrid-growth/scenario.json) | Let the returned function determine the size of a sequence. Obstruct the third row, clear it and restore the delimiter. | 10 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-hold](ms-delimgrid-hold/scenario.json) | Enter a two-cell delimiter in manual mode. Change the text, calculate its length before the extraction, then switch entry methods. | 13 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-delimgrid-ifna](ms-delimgrid-ifna/scenario.json) | Move the same fallback out of TEXTBEFORE into IFNA, then change the amount used in the function. | 0 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-kind](ms-delimgrid-kind/scenario.json) | Remove the delimiter, inspect the type of the fallback and then put the delimiter back. | 1 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-delimgrid-literal](ms-delimgrid-literal/scenario.json) | Use two literal delimiters, read the formula text and length, then enter the same expression through Formula2. | 12 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-manual](ms-delimgrid-manual/scenario.json) | Calculate a dependent before the extraction in manual mode. Change the function input and calculate the sheet, then restore the delimiter. | 9 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-matrix](ms-delimgrid-matrix/scenario.json) | Enter a split using the two-cell range for rows. Compare Formula with Formula2 entry on the same cell. | 3 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-named](ms-delimgrid-named/scenario.json) | Enter a named delimiter array and then reverse its elements without changing the source text. | 5 | 0 |
| [Microsoft / TEXTSPLIT function](https://support.microsoft.com/en-us/excel/functions/textsplit-function) | [ms-delimgrid-nested](ms-delimgrid-nested/scenario.json) | Compare SUM with SUMPRODUCT, IFERROR and an indexed padding value while the last argument is empty. | 8 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-number](ms-delimgrid-number/scenario.json) | Use an ordinary number as the fallback. Check the returned value and its type. | 0 | 0 |
| [Microsoft / TEXTSPLIT function](https://support.microsoft.com/en-us/excel/functions/textsplit-function) | [ms-delimgrid-omitted](ms-delimgrid-omitted/scenario.json) | Compare a trailing comma in the padding slot with an omitted argument and an explicit empty string. | 4 | 0 |
| [Exceljet / TEXTSPLIT with multiple delimiters](https://exceljet.net/videos/textsplit-with-multiple-delimiters) | [ms-delimgrid-overlap](ms-delimgrid-overlap/scenario.json) | Split on a comma or a comma with a space and pad shorter rows from a cell. Compare the internal array with the resulting spill. | 3 | 0 |
| [Microsoft / LAMBDA function](https://support.microsoft.com/en-us/excel/functions/lambda-function) | [ms-delimgrid-padcall](ms-delimgrid-padcall/scenario.json) | Make one row shorter than the other. Apply the function in the new padding position, then fill that position with text. | 6 | 0 |
| [Microsoft / LAMBDA function](https://support.microsoft.com/en-us/excel/functions/lambda-function) | [ms-delimgrid-padgrid](ms-delimgrid-padgrid/scenario.json) | Compare a lambda passed through INDEX with the same value read from the resulting spill. | 12 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-padtype](ms-delimgrid-padtype/scenario.json) | Pass a two-cell range as padding. Enter through Formula, change a pad, then enter the same expression through Formula2. | 6 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-delimgrid-range](ms-delimgrid-range/scenario.json) | Use the same two delimiters in worksheet cells and repeat the edits. | 0 | 0 |
| [Microsoft / TEXTSPLIT function](https://support.microsoft.com/en-us/excel/functions/textsplit-function) | [ms-delimgrid-readers](ms-delimgrid-readers/scenario.json) | Clear a numeric pad. Compare AVERAGE, MEDIAN and CONCAT inside the expression with their results on the spill. | 3 | 0 |
| [Microsoft / TEXTSPLIT function](https://support.microsoft.com/en-us/excel/functions/textsplit-function) | [ms-delimgrid-reduce](ms-delimgrid-reduce/scenario.json) | Leave the last slot empty and remove the need for padding by editing the input. Compare SUM with COUNT and explicit zero. | 8 | 0 |
| [Microsoft / TEXTAFTER function](https://support.microsoft.com/en-us/excel/functions/textafter-function) | [ms-delimgrid-result](ms-delimgrid-result/scenario.json) | Compare the same missing delimiter at the grid, inside TYPE, inside IFERROR and in strict array text. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-delimgrid-rows](ms-delimgrid-rows/scenario.json) | Enter the range on its first row, fill across the second row and one beyond it. Change the second delimiter and inspect both ends. | 31 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-delimgrid-spillref](ms-delimgrid-spillref/scenario.json) | Compare the two-cell reference with a spill reference and a computed list that give the same delimiters. | 6 | 0 |
| [Microsoft / TEXTBEFORE function](https://support.microsoft.com/en-us/excel/functions/textbefore-function) | [ms-delimgrid-switch](ms-delimgrid-switch/scenario.json) | Select a function or a number as the fallback without changing the text. Apply only a value with type 128. | 4 | 0 |
| [Microsoft / TOCOL function](https://support.microsoft.com/en-us/excel/functions/tocol-function) | [ms-delimgrid-tocol](ms-delimgrid-tocol/scenario.json) | Remove blanks before and after spilling a ragged split. Edit the padding cell and obstruct the second row. | 7 | 0 |
| [Microsoft / WRAPROWS function](https://support.microsoft.com/en-us/excel/functions/wraprows-function) | [ms-delimgrid-union](ms-delimgrid-union/scenario.json) | Wrap three items in pairs using a union as the pad. Compare direct INDEX with TOCOL and vary the width so the final row is full. | 0 | 12 |
| [Microsoft / WRAPCOLS function](https://support.microsoft.com/en-us/excel/functions/wrapcols-function) | [ms-delimgrid-unionlet](ms-delimgrid-unionlet/scenario.json) | Compare a wrapped column directly and inside LET. Change the input length to add or remove padding. | 0 | 5 |
| [Microsoft / WRAPROWS function](https://support.microsoft.com/en-us/excel/functions/wraprows-function) | [ms-delimgrid-wrap](ms-delimgrid-wrap/scenario.json) | Use one blank cell to pad both a wrapped vector and a split, and compare the new cell in each array. | 1 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-delimgrid-wrapper](ms-delimgrid-wrapper/scenario.json) | Compare a nested extraction inside LEN and SUM, and an extraction with an explicit @. | 5 | 0 |

### A sheet name at both ends of a range changes what survives deletion

**Delete the first of two rows. Excel can give either 3 or `#REF!` for what looked like the same sum. DNA Calc gives 3 in both cases.** Put 2 and 3 in A2 and A3 on a sheet called Data Set. Delete row 2 on that sheet.

| Formula before deletion | Excel after deletion | DNA Calc after deletion |
|---|---|---|
| [One sheet name](ms-shiftends-once/scenario.json) `=SUM('Data Set'!A2:A3)` | 3 | 3 |
| [Two sheet names](ms-shiftends-double/scenario.json) `=SUM('Data Set'!A2:'Data Set'!A3)` | `#REF!` | 3 |

Microsoft describes [how a range can survive deletion](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) and [how the colon joins references](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas). We varied how the endpoints are written. Unlike the earlier [formula text example](ms-reftext-copy/scenario.json), these workbooks use a sheet name containing a space so the two engines agree on the quotes at open.

#### Does the deleted cell have to be an endpoint?

- Excel changes the second formula to `=SUM('Data Set'!#REF!:'Data Set'!A2)`. DNA Calc keeps a one-cell range. Changing the survivor to 11 changes only the DNA Calc result. Reinserting a row leaves the error in place. Re-entering the original formula restores agreement.
- [Remove the middle](ms-shiftends-inside/scenario.json) and both forms agree. [Remove the far end](ms-shiftends-last/scenario.json) and Excel loses the explicit endpoint. Parenthesizing that endpoint makes both engines report `#REF!`. Both still read the second row through INDEX. [Delete a column](ms-shiftends-corner/scenario.json) to see the same distinction with fixed corners of a rectangle.
- [Remove both ends](ms-shiftends-gone/scenario.json) and both engines return a reference error, but FORMULATEXT shows two broken references in Excel and one in DNA Calc. [Reverse the endpoints](ms-shiftends-reverse/scenario.json) and insert a row between them. The totals agree while Excel preserves the order of the two addresses and DNA Calc puts the upper one first.
- [Defined names](ms-shiftends-name/scenario.json) carry the difference into SUM and ROWS. [Enter the formula live](ms-shiftends-typed/scenario.json) to compare a union and parentheses. The union keeps the error in Excel even after reinserting the row. [Manual calculation](ms-shiftends-manual/scenario.json) separates the change of formula text from the calculation of the totals and their readers. Calculating the readers first shows the broken address while the total still holds 5.

#### Shift just one cell

[Delete A2 and shift left](ms-shiftends-partial/scenario.json). With two sheet names Excel loses the endpoint even though a replacement appears immediately at A2. [Insert at A2 and shift down](ms-shiftends-shift/scenario.json) in a two-column rectangle. Excel starts at A3 and excludes the untouched B2 as well. When B2 changes from 7 to 17, Excel stays at 29 and DNA Calc goes from 36 to 46. Reversing the shift restores agreement.

#### Move an endpoint instead

- [Move A2 to B2](ms-shiftends-widen/scenario.json). Excel now reads the rectangle from B2 to A4 when the sheet is named twice. Writing 11 to B3 takes that sum to 21. DNA Calc still reads a single column and gives 8.
- [Move the endpoint across sheets](ms-shiftends-split/scenario.json). Excel returns `#VALUE!` when the endpoints are on different sheets. [Overwrite the last endpoint](ms-shiftends-onto/scenario.json) with a cell from inside the same range to get `#REF!` instead.

#### A deletion can make a range larger at the worksheet boundary

[Excel's grid](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) ends at row 1,048,576 and column XFD. The [range transformation in DNA Calc](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/reference/transform.rs#L425-L460) treats a whole axis specially. We tested areas that cover only part of it, down to a single cell.

- [Start with `=ROWS(A1048576:A1048576)`](ms-shiftends-floor/scenario.json) and delete row 2. Excel returns **2**. The first address moves up and the second stays on the last row. DNA Calc moves both addresses up and returns **1**. [Start one row higher](ms-shiftends-near/scenario.json) and the engines agree.
- [Put 5 in the last cell](ms-shiftends-live/scenario.json). After the deletion both sums still give 5. COUNTBLANK and INDEX already see the extra space in Excel. Enter 13 at the bottom. Excel gives 18 and DNA Calc gives 5. A direct reference to the old cell follows the 5 in both engines.
- [Delete two rows and then one more](ms-shiftends-repeat/scenario.json) to compare a one-cell area with a whole row, a whole column and a range ending at row 65,536. [Delete two columns](ms-shiftends-width/scenario.json) and the one-cell area at XFD becomes three columns wide in Excel. [Insert then delete](ms-shiftends-clip/scenario.json) to make an ordinary range touch the boundary temporarily. Re-entering the formula removes the difference.
- Compare [the first](ms-shiftends-head/scenario.json), [the last](ms-shiftends-tail/scenario.json) and [both](ms-shiftends-erase/scenario.json) of the bottom two rows. When the whole area is deleted both engines lose it. [A name and fixed references](ms-shiftends-fixed/scenario.json) test whether the boundary depends on dollar signs.
- [Name the sheet twice](ms-shiftends-separate/scenario.json) on a range ending in the last row, then delete an earlier row. In Excel both individual endpoints move up together. The same area with a single sheet name gains a row. This pairs the two findings in one workbook.

#### When the extra row becomes visible

Microsoft describes how [spilled arrays grow and encounter obstructions](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior). Here the observation cells are on a different worksheet from the edit.

- [Two deletions](ms-shiftends-spill/scenario.json) grow the Excel result from one cell to two and then three. Each new cell first shows zero. Filling the bottom of the source with 13 and then 23 takes the Excel sum from 5 to 18 to 41. DNA Calc keeps one cell and a sum of 5. [Delete only the cell above the last value](ms-shiftends-spillcell/scenario.json) to see growth without deleting a whole row.
- [Write into the second output cell](ms-shiftends-spillblock/scenario.json). Excel reports `#SPILL!` where DNA Calc still gives 5. Clear the obstruction and Excel shows the two cells again.
- [In manual mode](ms-shiftends-spillmanual/scenario.json), calculating only the readers leaves the size at one. Calculating the anchor puts zero in A2 in Excel. The next calculation of the readers reveals a height of two. [Edit the source first](ms-shiftends-spillhold/scenario.json) and both anchors eventually show 17, even with the different heights.

Of 31 workbooks, 27 show differences. The other four agree throughout. The replay also found 209 differences in formula text and 31 in spill cells. Counts include repeated observations at different steps. Constants and worksheet lists matched, and DNA Calc refused no operations.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-shiftends-clip --case ms-shiftends-corner --case ms-shiftends-double --case ms-shiftends-erase --case ms-shiftends-fixed --case ms-shiftends-floor --case ms-shiftends-gone --case ms-shiftends-head --case ms-shiftends-inside --case ms-shiftends-last --case ms-shiftends-live --case ms-shiftends-manual --case ms-shiftends-name --case ms-shiftends-near --case ms-shiftends-once --case ms-shiftends-onto --case ms-shiftends-partial --case ms-shiftends-repeat --case ms-shiftends-reverse --case ms-shiftends-separate --case ms-shiftends-shift --case ms-shiftends-spill --case ms-shiftends-spillblock --case ms-shiftends-spillcell --case ms-shiftends-spillhold --case ms-shiftends-spillmanual --case ms-shiftends-split --case ms-shiftends-tail --case ms-shiftends-typed --case ms-shiftends-widen --case ms-shiftends-width --out target/shiftends
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 31 workbooks and 202 states. Of 673 formula readings, 396 matched and 277 differed. A fresh Excel session reproduced all 202 states in 31 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / SUM function](https://support.microsoft.com/en-us/excel/functions/sum-function) | [ms-shiftends-clip](ms-shiftends-clip/scenario.json) | Insert a row that pushes the lower end to the bottom of the grid, then remove that row. Compare an area ending one row earlier. | 2 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-corner](ms-shiftends-corner/scenario.json) | Delete the last column of a rectangle with absolute endpoints. Check the width and the first and last surviving values. | 10 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-double](ms-shiftends-double/scenario.json) | Delete the first of two cells. Use the sheet name on both ends, refill the gap, then re-enter the formula. | 4 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-erase](ms-shiftends-erase/scenario.json) | Delete the last two rows in full. Compare a range wholly removed with a replacement value at the same address. | 0 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-fixed](ms-shiftends-fixed/scenario.json) | Compare a named range with mixed and fixed endpoints after deleting a row inside the range. | 12 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-floor](ms-shiftends-floor/scenario.json) | Delete row 2 with a one-cell range at the bottom of the sheet. | 3 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-gone](ms-shiftends-gone/scenario.json) | Delete both endpoints together and inspect the formula text before and after inserting replacement rows. | 5 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-head](ms-shiftends-head/scenario.json) | Delete the first of the last two rows. Refill the last cell and edit the surviving value. | 18 | 0 |
| [Microsoft / SUM function](https://support.microsoft.com/en-us/excel/functions/sum-function) | [ms-shiftends-inside](ms-shiftends-inside/scenario.json) | Delete the middle row and insert it again. Change both an interior value and an endpoint. | 0 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-last](ms-shiftends-last/scenario.json) | Delete the last cell of the range. Compare an explicit endpoint with an endpoint supplied by INDEX. | 4 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-live](ms-shiftends-live/scenario.json) | Compare a one-cell area with a plain address. Delete row 2, write the new last cell and edit the old value in its new location. | 10 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-manual](ms-shiftends-manual/scenario.json) | In manual mode calculate the readers, the two totals and the readers again, then change the remaining value. | 21 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-name](ms-shiftends-name/scenario.json) | Delete the first row of two absolute named ranges, then give the first name a new definition. | 4 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-near](ms-shiftends-near/scenario.json) | Move the same one-cell range one row away from the edge. | 0 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-once](ms-shiftends-once/scenario.json) | Repeat the deletion with the sheet name only on the first cell. | 0 | 0 |
| [Microsoft / Range operator](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-shiftends-onto](ms-shiftends-onto/scenario.json) | Cut an interior cell onto the final endpoint. Change each location after the cut. | 10 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-partial](ms-shiftends-partial/scenario.json) | Delete only A2 and shift cells left. Compare the replacement at the corner with the remaining area. | 4 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-repeat](ms-shiftends-repeat/scenario.json) | Delete two rows together and then one more. Compare the sizes of a one-cell area, a row range and a whole column. | 6 | 0 |
| [Microsoft / Range operator](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-shiftends-reverse](ms-shiftends-reverse/scenario.json) | Insert inside a range written from the bottom up. Read the formula text, write the new cell and remove the inserted row. | 5 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-separate](ms-shiftends-separate/scenario.json) | Write the sheet name on both ends of the last two cells, then delete an earlier row and enter a new last value. | 7 | 0 |
| [Microsoft / SUM function](https://support.microsoft.com/en-us/excel/functions/sum-function) | [ms-shiftends-shift](ms-shiftends-shift/scenario.json) | Insert a single cell at the top left and shift down. Edit the untouched cell next to it, then reverse the shift. | 2 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-shiftends-spill](ms-shiftends-spill/scenario.json) | Delete a row before the last cell and enter a new value at the bottom. Read the height, sum and new child. | 23 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-shiftends-spillblock](ms-shiftends-spillblock/scenario.json) | After the range grows, block the second output cell, clear it and write the last source value. | 20 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-shiftends-spillcell](ms-shiftends-spillcell/scenario.json) | Delete the cell above the last one, shifting the last value up. Write a new last value. | 15 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-shiftends-spillhold](ms-shiftends-spillhold/scenario.json) | Change the bottom value with calculation held. Delete the row just above it and recalculate in stages. | 13 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-shiftends-spillmanual](ms-shiftends-spillmanual/scenario.json) | Delete a row in manual mode. Calculate the readers first, then the anchor and then the readers again. | 23 | 0 |
| [Microsoft / Range operator](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-shiftends-split](ms-shiftends-split/scenario.json) | Move the first cell to the sheet with the formula and back. Inspect the error and the remaining total. | 7 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-shiftends-tail](ms-shiftends-tail/scenario.json) | Delete just the last row. Refill it, then edit the row above. | 14 | 0 |
| [How to correct a #REF! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-ref-error) | [ms-shiftends-typed](ms-shiftends-typed/scenario.json) | Enter the repeated sheet name in a running workbook. Compare a union with a parenthesized endpoint, then retype after a deletion. | 9 | 0 |
| [Microsoft / Range operator](https://support.microsoft.com/en-us/excel/using-calculation-operators-in-excel-formulas) | [ms-shiftends-widen](ms-shiftends-widen/scenario.json) | Move an endpoint sideways into the next column. Write a value in the rectangle between the new endpoints. | 12 | 0 |
| [Microsoft / COLUMNS function](https://support.microsoft.com/en-us/excel/functions/columns-function) | [ms-shiftends-width](ms-shiftends-width/scenario.json) | Delete two columns to the left of XFD. Check the new width and write into both vacant columns. | 14 | 0 |

### Which cells a formula reads after a cut

**Cut A1 onto A2 in a two-cell sum. Excel changes the sum to `SUM(A2:A2)`. DNA Calc changes it to `SUM(A1:A1)`.** Start with 2 and 3. Immediately after the move Excel gives 2 and DNA Calc gives 0. Enter 11 in the empty A1. Excel still gives 2 and DNA Calc gives 11. The disagreement survives full calculation and rebuild.

A [Microsoft Community report by rpr-nospam](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) describes Excel shrinking an absolute four-cell sum after one end moves inside it. We also tested what happens at the other edge, when only the destination intersects the sum and when the move extends a range. Microsoft documents [Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut), [Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) and [FillDown](https://learn.microsoft.com/en-us/office/vba/api/excel.range.filldown). The [reference transformation in DNA Calc](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/reference/transform.rs#L1297-L1332) suggested varying source and destination separately. All comparisons below are from our own workbooks.

#### Which end survives?

- [Down](ms-recalcmap-down/scenario.json) reproduces the two-cell example above. [Up](ms-recalcmap-up/scenario.json) reverses which address each engine keeps. [Copy](ms-recalcmap-copy/scenario.json) and [fill](ms-recalcmap-fill/scenario.json) agree throughout.
- [Horizontal](ms-recalcmap-horizontal/scenario.json) moves A1 to C1. The total initially agrees even though the reference has already changed. COLUMNS and FORMULATEXT expose the difference before we refill A1. [Moving between interior cells](ms-recalcmap-interior/scenario.json) agrees throughout. [Move the first cell out and back](ms-recalcmap-return/scenario.json) in a three-row sum. Excel restores A1:A3 while DNA Calc ends up with A2:A3. Re-entering the original formula restores agreement.
- [Extend](ms-recalcmap-extend/scenario.json) moves A2 one row below A1:A2. Excel expands the formula to A1:A3. DNA Calc keeps A1:A2. [Leave a gap](ms-recalcmap-gap/scenario.json) and Excel includes the intervening value in A3, giving 10 against 2. [Moving the entire pair](ms-recalcmap-whole/scenario.json) preserves agreement.
- [Overwrite](ms-recalcmap-overwrite/scenario.json) starts outside the reference. Excel still sums A1:A2 for 13. DNA Calc drops the destination from the sum and returns 2. Both still read the same value from A2 directly. [Across sheets](ms-recalcmap-across/scenario.json) puts the new value in the first position. [Remote](ms-recalcmap-remote/scenario.json) shows the same move read from two sheets.

#### Partial and overlapping blocks

- [Move two rows](ms-recalcmap-block/scenario.json) into rows 3 and 4. For an original A1:A3, Excel reads A3:A4 and DNA Calc reads A1:A2. [Slide two rows up by one](ms-recalcmap-overlap/scenario.json) and Excel keeps A1:A1 for the original A1:A2 while DNA Calc reports `#REF!`.
- [Move an entire top edge](ms-recalcmap-edge/scenario.json), [overwrite a corner](ms-recalcmap-corner/scenario.json) or [slide a square diagonally](ms-recalcmap-diagonal/scenario.json). These cases compare references of different widths and heights against the same move. For example, after the diagonal move Excel reduces A2:C3 to B3:C3 while DNA Calc uses A2:A3.

#### Effects on calculation

- [Name](ms-recalcmap-name/scenario.json) compares an absolute named range with a direct reference and INDIRECT. Only Excel shortens the named range to three rows. Resetting its definition restores agreement for the name, leaving the direct sums different. INDIRECT agrees throughout. [Union](ms-recalcmap-union/scenario.json) checks overlapping areas and the first value returned by INDEX.
- [Criteria](ms-recalcmap-criteria/scenario.json) shows two consequences in SUMIF. Moving the first value changes which row the criterion pairs with. With the moved range as the sum range, changing A5 from 11 to 31 takes Excel from 25 to 45. DNA Calc stays at 14. A5 was outside the original four rows.
- A [range spill and a sorted copy](ms-recalcmap-spill/scenario.json) give three rows in Excel and four in DNA Calc. [Move an endpoint outward](ms-recalcmap-spillgrow/scenario.json) and Excel spills three rows against two. [Manual calculation](ms-recalcmap-manual/scenario.json) exposes the sequence. Both sums hold 5 after the cut. Calculating the readers first exposes different formula text. Calculating the sum gives 2 versus 0. The reader that multiplies it by 10 still holds 50 until calculated again.

#### What recalculates when the input values stay the same

Charles Williams describes [dependencies across sheets](https://www.decisionmodels.com/calcsecretsd.htm) and [actions that trigger recalculation](https://www.decisionmodels.com/calcsecretsi.htm). These cases reuse the [saved error observation](ms-numtxt-cached/scenario.json). All use a local formula literal and require no connection. In Excel the saved value of `=#GETTING_DATA` opens as `#N/A` while its saved ERROR.TYPE reader can still hold 8. DNA Calc gives `#GETTING_DATA` and 8. The opening difference was already known. Inspect the changes after the operation. An Excel reader can change to 7 if it reads the saved error, or the source can change to `#GETTING_DATA` on calculation.

- [Copy 1 over 1](ms-recalcmap-samecopy/scenario.json) and Excel changes the destination reader to 7. The source reader stays at 8 until we copy the source onto itself. [Fill down](ms-recalcmap-samefill/scenario.json) changes the two destination readers to 7 while the first stays at 8. [Cross-sheet copy](ms-recalcmap-samecross/scenario.json) produces the destination effect on both sheets. DNA Calc keeps all three sets of readers at 8.
- [Assign a name](ms-recalcmap-samename/scenario.json) first to its original address and then to another cell holding 1. Only the second operation changes the name reader to 7. The direct readers stay at 8. [Move a tab and then rename it](ms-recalcmap-tabs/scenario.json) as a control. Both sheets retain the opening error and reader values through ordinary and sheet calculation. Full calculation restores agreement in these cases.

#### Why the positions of name references matter

Put `=PickHere` in B1 and A2. Redirect the name from J1 to J2. Both cells contain 1. The formulas in A1 and B2 have no reference to that name.

- With [error literals in A1 and B2](ms-recalcmap-namediagonal/scenario.json), both change from `#N/A` to `#GETTING_DATA` in Excel on the name change. [Leave B2 empty](ms-recalcmap-namecorner/scenario.json) and A1 still changes. [Replace A2 with =1](ms-recalcmap-nameconstant/scenario.json) and both literals keep their saved values through ordinary calculation.
- With [ERROR.TYPE readers in A1 and B2](ms-recalcmap-namereaders/scenario.json), Excel changes both results from 8 to 7 while F1, the error they read, stays at `#N/A`. DNA Calc keeps both at 8. Full calculation restores agreement. The contrast isolates an effect of layout without assuming how Excel selects cells to calculate.

Across the group, 29 workbooks show differences and four match throughout. The replay also found 192 differences in formula text and 27 in spill cells. These counts include repeated observations across steps. There were no refusals. Constants and sheet lists agreed throughout.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-recalcmap-across --case ms-recalcmap-block --case ms-recalcmap-copy --case ms-recalcmap-corner --case ms-recalcmap-criteria --case ms-recalcmap-diagonal --case ms-recalcmap-down --case ms-recalcmap-edge --case ms-recalcmap-extend --case ms-recalcmap-fill --case ms-recalcmap-gap --case ms-recalcmap-horizontal --case ms-recalcmap-interior --case ms-recalcmap-manual --case ms-recalcmap-name --case ms-recalcmap-nameconstant --case ms-recalcmap-namecorner --case ms-recalcmap-namediagonal --case ms-recalcmap-namereaders --case ms-recalcmap-overlap --case ms-recalcmap-overwrite --case ms-recalcmap-remote --case ms-recalcmap-return --case ms-recalcmap-samecopy --case ms-recalcmap-samecross --case ms-recalcmap-samefill --case ms-recalcmap-samename --case ms-recalcmap-spill --case ms-recalcmap-spillgrow --case ms-recalcmap-tabs --case ms-recalcmap-union --case ms-recalcmap-up --case ms-recalcmap-whole --out target/recalcmap
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 33 workbooks and 206 states. Of 755 formula readings, 395 matched and 360 differed. A fresh Excel session reproduced all 206 states in 33 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-across](ms-recalcmap-across/scenario.json) | Move a cell into the first position of a sum on another sheet. Check totals on both sheets. | 10 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-block](ms-recalcmap-block/scenario.json) | Move two rows together. Compare totals that include the destination partly and completely. | 14 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-recalcmap-copy](ms-recalcmap-copy/scenario.json) | Copy the same first value over the second, leaving the original in place. | 0 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-corner](ms-recalcmap-corner/scenario.json) | Overwrite a corner and the end of a column with the same diagonal move. | 5 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-criteria](ms-recalcmap-criteria/scenario.json) | Move the first number over the second, once as a criterion and once as a value to sum. Edit the cell just past the original sum range. | 16 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-diagonal](ms-recalcmap-diagonal/scenario.json) | Move a square diagonally into a partly overlapping square. Observe a corner and a full edge. | 10 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-down](ms-recalcmap-down/scenario.json) | Move the first of two values over the second. Refill the vacated cell, then change the destination. | 5 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-edge](ms-recalcmap-edge/scenario.json) | Move a complete top edge down one row. Compare a narrower reference and the full rectangle. | 9 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-extend](ms-recalcmap-extend/scenario.json) | Move the bottom cell one row down. Change the newly covered cell and the hole. | 10 | 0 |
| [Microsoft / Range.FillDown](https://learn.microsoft.com/en-us/office/vba/api/excel.range.filldown) | [ms-recalcmap-fill](ms-recalcmap-fill/scenario.json) | Fill the first value down to the second and repeat the input edits. | 0 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-gap](ms-recalcmap-gap/scenario.json) | Leave a gap between the moved endpoint and its original range. | 10 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-horizontal](ms-recalcmap-horizontal/scenario.json) | Move the first value into the middle of a fully absolute four-cell sum, then refill the first cell. | 14 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-interior](ms-recalcmap-interior/scenario.json) | Move between the two interior cells, leaving both endpoints in place. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-recalcmap-manual](ms-recalcmap-manual/scenario.json) | Cut in manual mode. Calculate the reader, source and reader separately, then recalculate the sheet. | 27 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-name](ms-recalcmap-name/scenario.json) | Compare a named range, direct reference and text address. Change the vacated cell, then redefine the name. | 8 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-nameconstant](ms-recalcmap-nameconstant/scenario.json) | Replace one of the two name references with a formula returning the same number. | 6 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-namecorner](ms-recalcmap-namecorner/scenario.json) | Keep two references to a changed name and a single error literal in the corner between them. | 1 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-namediagonal](ms-recalcmap-namediagonal/scenario.json) | Redirect a name used on opposite corners of a square. Observe two independent error literals at the other corners. | 2 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-namereaders](ms-recalcmap-namereaders/scenario.json) | Place two readers in the opposite corners from the name references. Check the error source separately. | 7 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-overlap](ms-recalcmap-overlap/scenario.json) | Slide two cells up by one. Compare a partially covered range with the whole source. | 15 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-overwrite](ms-recalcmap-overwrite/scenario.json) | Bring an unrelated cell into the last row of a sum and edit both locations. | 5 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-remote](ms-recalcmap-remote/scenario.json) | Observe a cut on Grid from both worksheets. Change the target and then the source. | 10 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-return](ms-recalcmap-return/scenario.json) | Move an endpoint away and back. Compare the round trip with re-entering the original formula. | 5 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-recalcmap-samecopy](ms-recalcmap-samecopy/scenario.json) | Copy 1 over 1, then copy the source onto itself. Compare a third cell left alone. | 20 | 0 |
| [Microsoft / Range.Copy](https://learn.microsoft.com/en-us/office/vba/api/excel.range.copy) | [ms-recalcmap-samecross](ms-recalcmap-samecross/scenario.json) | Copy 1 between sheets. Compare observers of each end on both sheets, then reverse the direction. | 24 | 0 |
| [Microsoft / Range.FillDown](https://learn.microsoft.com/en-us/office/vba/api/excel.range.filldown) | [ms-recalcmap-samefill](ms-recalcmap-samefill/scenario.json) | Fill three equal values from the top. Compare the first row with the remaining rows. | 20 | 0 |
| [Charles Williams / Adding, changing or deleting defined names](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-samename](ms-recalcmap-samename/scenario.json) | Repeat the name definition, redirect it to an equal cell and then change the new input. | 16 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-spill](ms-recalcmap-spill/scenario.json) | Track a range and a sorted copy. Compare spill height and the last item after the move. | 29 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-spillgrow](ms-recalcmap-spillgrow/scenario.json) | Move one endpoint out of the original pair and into the next row. Observe the resulting spill and its total. | 12 | 0 |
| [Charles Williams / Renaming worksheets and changing worksheet position](https://www.decisionmodels.com/calcsecretsi.htm) | [ms-recalcmap-tabs](ms-recalcmap-tabs/scenario.json) | Move a worksheet and then rename it. Measure both sides of the cross-sheet references. | 30 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-union](ms-recalcmap-union/scenario.json) | Compare two overlapping areas as separate arguments and as a union. Inspect the first surviving cell with INDEX. | 15 | 0 |
| [rpr-nospam / Moving a cell within a sum](https://techcommunity.microsoft.com/discussions/excelgeneral/in-excel-cut-and-paste-may-change-the-cell-range-set-in-a-formula/4465923) | [ms-recalcmap-up](ms-recalcmap-up/scenario.json) | Reverse the move and check which endpoint now controls the total. | 5 | 0 |
| [Microsoft / Range.Cut](https://learn.microsoft.com/en-us/office/vba/api/excel.range.cut) | [ms-recalcmap-whole](ms-recalcmap-whole/scenario.json) | Move the entire reference into a new column and refill the vacated cells. | 0 | 0 |

### Strict text, empty cells and saved error values

**Two quotation marks change a lookup, a spill and whether a result fits in one cell.** A separate finding below uses a saved error to show which formulas recalculate when a filter leaves every row visible. We started with [NUMBERVALUE](https://support.microsoft.com/en-us/excel/functions/numbervalue-function) and [Exceljet's examples of decimal and group separators](https://exceljet.net/functions/numbervalue-function). We found no new reproducible numeric difference in the conversion probes with explicit separators, percentages and long decimals. Converting values back to text exposed the following distinctions.

#### Which errors become quoted text?

Microsoft documents the concise and strict forms of [VALUETOTEXT](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) and [ARRAYTOTEXT](https://support.microsoft.com/en-us/excel/functions/arraytotext-function). Strict format quotes text. The error cases below are measurements. DNA Calc's [text conversion](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/text_format.rs#L634-L677) suggested comparing error values with text containing the same characters.

- [Zero rows](ms-numtxt-zero/scenario.json) in `VALUETOTEXT(SEQUENCE(A1),1)` give the eight characters `"#CALC!"` in Excel at step 1. DNA Calc gives the six characters `#CALC!`. Both results are text. [Concise format](ms-numtxt-compact/scenario.json) agrees. Compare [FILTER with no matches](ms-numtxt-filter/scenario.json) and [a blocked sequence](ms-numtxt-blocked/scenario.json), where Excel also quotes `#SPILL!`.
- [Six traditional errors](ms-numtxt-classic/scenario.json) stay unquoted in both engines. [A single error and an array containing it](ms-numtxt-inline/scenario.json) behave differently. At step 1 VSTACK receives the failed SEQUENCE directly in C1 and both engines return an error. In C2 it receives the same error through a cell, and Excel quotes it inside the list. [A row and its transpose](ms-numtxt-row/scenario.json) show what happens to the quotes when a second conversion escapes them.
- In [keys](ms-numtxt-keys/scenario.json), an actual error and its text lookalike produce one distinct strict key in Excel and two in DNA Calc. [Manual calculation](ms-numtxt-manual/scenario.json) traces equality of the strict and concise strings through a dependent sequence and its sum. At step 8 the totals are 6 in Excel and 1 in DNA Calc.
- At the [32,767-character limit](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits), [one more padding character](ms-numtxt-limit/scenario.json) changes the result type. With a zero-row sequence and padding of 32,755 characters, Excel gives `#CALC!` and DNA Calc reports a length of 32,766. The blocked sequence reaches that boundary one character earlier.

#### A blank selected by an error handler

[TrumpExcel](https://trumpexcel.com/excel-functions/arraytotext/) shows how blanks affect a list. Microsoft describes empty inputs in [IFERROR](https://support.microsoft.com/en-us/excel/functions/iferror-function) and [IFNA](https://support.microsoft.com/en-us/excel/functions/ifna-function).

- [Clear A1](ms-numtxt-blank/scenario.json) in `ARRAYTOTEXT(IFERROR(A1,0),1)`. At step 1 Excel gives `#VALUE!` and DNA Calc gives the text `{}`. Concise mode gives the error versus empty text. Entering an empty string formula or zero restores agreement. Compare [a blank fallback](ms-numtxt-fallback/scenario.json) and [stacking the result beside 1](ms-numtxt-blankstack/scenario.json).
- For a two-cell fallback, [another IF](ms-numtxt-branch/scenario.json) can change a blank position to zero in DNA Calc. Compare [building the fallback with VSTACK or SORT](ms-numtxt-arrayblank/scenario.json). Strict text distinguishes `{;7}` from `{0;7}`.

#### When DNA Calc refuses the calculation

These readings are separate from returned values. [VSTACK](https://support.microsoft.com/en-us/excel/functions/vstack-function) combines arrays vertically. We varied the selected array, the function around it and the reader. The [evaluation code](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/run.rs#L1941-L1954) names one refusal involving a legacy formula taking one value.

- [The nested stack](ms-numtxt-wrapper/scenario.json) opens with `{1;2}` in Excel. DNA Calc refuses ARRAYTOTEXT around the stack. Reading the branch directly and spilling the stack separately both work. At zero rows IFERROR supplies 0 and the refusal clears. Both [using TRANSPOSE](ms-numtxt-transpose/scenario.json) and [binding the result in LET](ms-numtxt-bind/scenario.json) give matching controls.
- [ROWS and SUMPRODUCT](ms-numtxt-consumers/scenario.json) also encounter the refusal where SUM succeeds. [Formula entry](ms-numtxt-entry/scenario.json) gives a refusal after both Formula2 and Formula entry while the fixed array agrees. [A literal array](ms-numtxt-constant/scenario.json) separates the effect from SEQUENCE. [Selecting a range](ms-numtxt-select/scenario.json) gives a distinct `AreaAsValue` refusal. Adding zero to the same range avoids it.

#### Hiding and filtering can expose a saved error

These examples use the **literal** `=#GETTING_DATA`. They involve no data connection, add-in or pending request. Microsoft assigns [ERROR.TYPE](https://support.microsoft.com/en-us/excel/functions/error-type-function) codes 7 to `#N/A` and 8 to `#GETTING_DATA`. [Excel recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) describes how an edit marks dependents for calculation. The literal lets us see which formulas use the saved value and which see the recalculated one.

- In [cached](ms-numtxt-cached/scenario.json) the worksheet XML stores `#N/A` in B1 and 8 in C1. Excel opens with that pair. DNA Calc gives `#GETTING_DATA` and 8. At step 2 a new copy of `=ERROR.TYPE(B1)` returns 7 alongside 8 in Excel and 8 alongside 8 in DNA Calc. Re-entering the source restores agreement. [NA()](ms-numtxt-cachedna/scenario.json) agrees throughout.
- [Calculate readers first](ms-numtxt-cachedorder/scenario.json) and Excel changes the error code to 7, selects the IFNA fallback and grows a dependent sequence to three rows with a sum of 6. DNA Calc keeps one row and 1. Refreshing the source alone leaves the downstream differences until the next two range calculations. [Calculate the source first](ms-numtxt-cachedsource/scenario.json) to avoid that growth.
- In [same](ms-numtxt-same/scenario.json) rewriting 1 over 1 changes the reader that adds zero times that input. Repeating a different 1, the one used by the source, restores agreement.
- [Hide row 2](ms-numtxt-hide/scenario.json) and compare B2 with B3. Both depend on unchanged numbers. At step 2 B2 changes from `#N/A` to `#GETTING_DATA` in Excel while B3 stays at `#N/A`. DNA Calc gives `#GETTING_DATA` for both throughout. The plain reader of B1 keeps 8 while both SUBTOTAL readers give 7 in Excel. [Filtering out a row](ms-numtxt-filtered/scenario.json) and [keeping every record](ms-numtxt-filterall/scenario.json) both refresh the sources that read the two records. The formula reading F8 outside the list keeps its saved error until row 8 is hidden.
- [Hiding the literal's own row](ms-numtxt-anchor/scenario.json) refreshes its readers without refreshing the literal. Inserting an unused row below the data restores agreement at step 5. [A spill child](ms-numtxt-child/scenario.json) stays at `#N/A` in Excel after calculating B2 alone. Calculating the anchor B1 restores `#GETTING_DATA` at step 5 and recalculating the readers at step 6 restores agreement there.

Counts include repeated observations and dependent formulas. The comparison flags affected arrays at their anchors and separately reports 30 differing spill child readings. No formula text or constant differences were recorded in this group. The ISO timestamp from an exploratory entry test was excluded because PowerShell converted it to a date before writing it to Excel.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-numtxt-anchor --case ms-numtxt-arrayblank --case ms-numtxt-bind --case ms-numtxt-blank --case ms-numtxt-blankstack --case ms-numtxt-blocked --case ms-numtxt-branch --case ms-numtxt-cached --case ms-numtxt-cachedna --case ms-numtxt-cachedorder --case ms-numtxt-cachedsource --case ms-numtxt-child --case ms-numtxt-classic --case ms-numtxt-compact --case ms-numtxt-constant --case ms-numtxt-consumers --case ms-numtxt-entry --case ms-numtxt-fallback --case ms-numtxt-filter --case ms-numtxt-filterall --case ms-numtxt-filtered --case ms-numtxt-hide --case ms-numtxt-inline --case ms-numtxt-keys --case ms-numtxt-limit --case ms-numtxt-manual --case ms-numtxt-row --case ms-numtxt-same --case ms-numtxt-select --case ms-numtxt-transpose --case ms-numtxt-wrapper --case ms-numtxt-zero --out target/numtxt
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 32 workbooks and 249 states. Of 1,304 formula readings, 959 matched and 315 differed. DNA Calc refused 30 readings. A fresh Excel session reproduced all 249 states in 32 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-anchor](ms-numtxt-anchor/scenario.json) | Hide the row containing the error literal, then insert an unused row beyond the data. | 44 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-numtxt-arrayblank](ms-numtxt-arrayblank/scenario.json) | Clear one element in a fallback made with VSTACK or SORT. Compare a plain range and an explicit zero. | 2 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-numtxt-bind](ms-numtxt-bind/scenario.json) | Use LET to store a result before stacking it. Compare a literal array and a sequence. | 0 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-numtxt-blank](ms-numtxt-blank/scenario.json) | Clear a numeric cell under IFERROR. Compare both output formats, an empty string and zero. | 15 | 0 |
| [TrumpExcel / ARRAYTOTEXT Function in Excel](https://trumpexcel.com/excel-functions/arraytotext/) | [ms-numtxt-blankstack](ms-numtxt-blankstack/scenario.json) | Put a cleared input under VSTACK beside a number. Contrast the direct input and IFERROR. | 5 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-numtxt-blocked](ms-numtxt-blocked/scenario.json) | Grow into an occupied cell, switch to zero rows, clear the obstacle and grow again. | 9 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-numtxt-branch](ms-numtxt-branch/scenario.json) | Pass a selected two-cell range through IF. Compare the same fallback passed directly to ARRAYTOTEXT. | 3 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-cached](ms-numtxt-cached/scenario.json) | Open a local error literal, enter a copy of an existing reader, then re-enter the source. | 6 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-cachedna](ms-numtxt-cachedna/scenario.json) | Open the same readers with an ordinary NA error and repeat formula entry. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-numtxt-cachedorder](ms-numtxt-cachedorder/scenario.json) | Refresh readers before a saved error. Track a fallback, text, sequence and total through both calculation passes. | 27 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-numtxt-cachedsource](ms-numtxt-cachedsource/scenario.json) | Calculate the source before its readers in manual mode. | 5 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-child](ms-numtxt-child/scenario.json) | Place the error in a spill child. Hide the child row, then calculate the child and anchor separately. | 20 | 0 |
| [Microsoft / ARRAYTOTEXT function](https://support.microsoft.com/en-us/excel/functions/arraytotext-function) | [ms-numtxt-classic](ms-numtxt-classic/scenario.json) | Switch from strict to concise text for six traditional errors, an empty sequence and a blocked sequence. | 6 | 0 |
| [Microsoft / VALUETOTEXT function](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-numtxt-compact](ms-numtxt-compact/scenario.json) | Run the same sequence through concise VALUETOTEXT. | 0 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-numtxt-constant](ms-numtxt-constant/scenario.json) | Stack a literal array selected by IFNA, then replace it with a scalar and restore it as the fallback. | 0 | 4 |
| [Microsoft / ROWS function](https://support.microsoft.com/en-us/excel/functions/rows-function) | [ms-numtxt-consumers](ms-numtxt-consumers/scenario.json) | Count rows and sum the same stack with SUMPRODUCT and SUM. Remove the error handler as a control. | 0 | 10 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-numtxt-entry](ms-numtxt-entry/scenario.json) | Enter a formula in an empty cell. Compare both entry methods with a fixed array and remove the stack. | 0 | 7 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-numtxt-fallback](ms-numtxt-fallback/scenario.json) | Clear the selected fallback in IFNA and IFERROR, then choose the other branch. | 4 | 0 |
| [Microsoft / VALUETOTEXT function](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-numtxt-filter](ms-numtxt-filter/scenario.json) | Leave a filter with no rows. Compare a generated error, literal error text and an empty string. | 2 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-filterall](ms-numtxt-filterall/scenario.json) | Apply a filter that keeps both records, reapply it and remove it. Then hide the outlying row. | 28 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-filtered](ms-numtxt-filtered/scenario.json) | Hide one record by filtering. Compare an unchanged visible row and an input outside the filter. | 28 | 0 |
| [Microsoft / ERROR.TYPE function](https://support.microsoft.com/en-us/excel/functions/error.type-function) | [ms-numtxt-hide](ms-numtxt-hide/scenario.json) | Show a visible row, hide it twice, then hide the outlying precedent. Compare direct and subtotal readers. | 38 | 0 |
| [Microsoft / ARRAYTOTEXT function](https://support.microsoft.com/en-us/excel/functions/arraytotext-function) | [ms-numtxt-inline](ms-numtxt-inline/scenario.json) | Compare an error passed to VSTACK directly, through a cell and inside an array created by IF. | 2 | 0 |
| [Microsoft / UNIQUE function](https://support.microsoft.com/en-us/excel/functions/unique-function) | [ms-numtxt-keys](ms-numtxt-keys/scenario.json) | Compare real errors with text lookalikes. Measure exact matches and distinct keys. | 12 | 0 |
| [Microsoft / Excel specifications and limits](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits) | [ms-numtxt-limit](ms-numtxt-limit/scenario.json) | Increase the padding by one character at a time with an empty or obstructed sequence. | 12 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-numtxt-manual](ms-numtxt-manual/scenario.json) | Refresh the source, text, equality, sequence and total separately. Repeat with a blocked source and recover. | 31 | 0 |
| [Microsoft / VALUETOTEXT function](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-numtxt-row](ms-numtxt-row/scenario.json) | Put the error in the middle of a row. Compare the original range, its transpose and a second round of quoting. | 3 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-numtxt-same](ms-numtxt-same/scenario.json) | Rewrite one over one in an input to one reader, then change it in the formula that produces the error. | 9 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-numtxt-select](ms-numtxt-select/scenario.json) | Switch a fallback between a range and a scalar, and compare the selected range with arithmetic on it. | 0 | 4 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-numtxt-transpose](ms-numtxt-transpose/scenario.json) | Substitute TRANSPOSE for VSTACK, keeping the same sequence and error handler. | 0 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-numtxt-wrapper](ms-numtxt-wrapper/scenario.json) | Wrap the sequence in IFERROR before stacking it. Compare a direct text conversion and a standalone spill. | 0 | 5 |
| [Microsoft / VALUETOTEXT function](https://support.microsoft.com/en-us/excel/functions/valuetotext-function) | [ms-numtxt-zero](ms-numtxt-zero/scenario.json) | Reduce a sequence to zero rows inside strict VALUETOTEXT and regrow it. | 4 | 0 |

### Depreciation at the limits of binary64

**Changing the end of a VDB interval by one representable step can reverse which engine returns zero.** The tests also isolate a disappearing DDB charge, a rounded input that Excel treats differently across depreciation functions, and an evaluation refusal. The extreme amounts are synthetic. The same saved files were checked in a second Excel session.

[ExcelFinancialFunctions](https://fsprojects.github.io/ExcelFinancialFunctions/compatibility.html) reports that splitting a year into halves can change the VDB total in Excel. Our [ordinary-scale control](ms-dep-halves/scenario.json) measures both halves, a full year and DDB. Microsoft describes [partial periods and the switch to straight line](https://support.microsoft.com/en-us/excel/functions/vdb-function), [DDB](https://support.microsoft.com/en-us/excel/functions/ddb-function) and [Excel's numeric limits](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result). At a half-year split the two amounts sum to about 7.54438 and the full year gives 7.69231 in both engines. Turning off the switch makes the totals agree. The exact boundaries below come from our experiments.

#### Moving a charge across a period boundary

Let M be `2^-1022`, the smallest positive normal binary64 number. Multiplying the results by `2^1022` makes the differences easy to read.

- In [endpoint](ms-dep-endpoint/scenario.json) the cost is 1.5M, salvage M, life two and factor two. At step 2 the interval runs from zero to one. The default VDB gives zero in Excel and M/2 in DNA Calc. With switching disabled they agree. At step 3, increasing the endpoint from `3ff0000000000000` to `3ff0000000000001` restores agreement for the default. With switching disabled Excel now gives M/2 and DNA Calc gives zero. Compare [one step down in cost](ms-dep-cost/scenario.json) and [changing the factor](ms-dep-factor/scenario.json).
- [A second charge](ms-dep-second/scenario.json) changes an already normal total. At two years the default gives 2M in Excel and 2.5M in DNA Calc. One step past two with switching disabled gives 2.5M in Excel and 2M in DNA Calc. [Moving the start](ms-dep-window/scenario.json) and [subtracting cumulative charges](ms-dep-split/scenario.json) distinguish the interval from its two endpoints.
- [DDB](ms-dep-sixth/scenario.json) with cost M, zero salvage, eight periods and factor four agrees at period five. At six Excel gives zero and DNA Calc returns `0000800000000000` (M/32). [Double the cost](ms-dep-threshold/scenario.json) and the difference disappears. At multiplier bits `3ffffffffffffff0` both engines still give zero. One step down to `3fffffffffffffef`, DNA Calc gives `0000ffffffffffff`. The explicit comparison with zero then differs even though IF using the charge itself agrees. [Fractional periods](ms-dep-fraction/scenario.json) first diverge four representable steps above five, at `4014000000000004`. [Changing salvage](ms-dep-salvage/scenario.json) from M to zero also exposes the difference.
- [Manual calculation](ms-dep-manual/scenario.json) separates the new charge from the zero test and its dependent. At steps 4, 5 and 6 the divergence reaches B1, then its readers in column C, then D1. [A spilled DDB result](ms-dep-spill/scenario.json) controls a second array. At step 1 Excel produces one row and a sum of 1. DNA Calc produces three rows and a sum of 6.

#### Rounding before calculating depreciation

Microsoft describes [rounding to the left of the decimal point](https://support.microsoft.com/en-us/excel/functions/round-function) and [first-year months in DB](https://support.microsoft.com/en-us/excel/functions/db-function). The main examples start with a finite input and use a live change from 7 to 8 in `ROUND(A1*1E307*2,-308)`. This avoids the saved overflow value in [the earlier DCOUNT example](ms-dbedit-cached/scenario.json).

- As [salvage in DB](ms-dep-first/scenario.json), the rounded amount gives a first charge of 100 in Excel and `#NUM!` in DNA Calc. [Six months](ms-dep-months/scenario.json) splits the Excel amount into 50 and 50. [Digit counts](ms-dep-digits/scenario.json) compare ROUND with ROUNDUP and ROUNDDOWN.
- For [VDB with the rounded lifetime](ms-dep-life/scenario.json), the default for the first year gives `#DIV/0!` in Excel and `#NUM!` in DNA Calc. With switching disabled the second year gives zero in Excel and `#NUM!` in DNA Calc. [Separate range calculations](ms-dep-recalc/scenario.json) track when the two errors reach their readers. [Multiplication by one](ms-dep-arithmetic/scenario.json) and [an ordinary power error](ms-dep-ordinaryerror/scenario.json) restore agreement.
- [AMORLINC and AMORDEGRC](ms-dep-dated/scenario.json) both return zero in Excel for the positive rounded cost where DNA Calc returns `#NUM!`. Test [the period](ms-dep-period/scenario.json) and [the rate](ms-dep-rate/scenario.json) independently. Only AMORLINC differs for the rate. Changing the cost input from 8 to −8 restores agreement in the dated example.
- [A negated cost and NA() in the basis](ms-dep-basis/scenario.json) give `#N/A` in Excel. DNA Calc refuses the calculation. The unnegated argument and a basis of `1/0` agree. With [a reference to the error](ms-dep-basisref/scenario.json), both engines return `#N/A`. Writing `NA()` directly in the formula triggers the refusal at step 2, which persists through full calculation. Restoring the reference clears it. Refused readings are counted separately.

The implementation suggested testing the [two interval calculations](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/depreciation_family.rs#L452-L632), [DDB remainder](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/depreciation_family.rs#L740-L765) and [argument checks for the dated functions](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/financial.rs#L251-L280). The comparisons identify where the outputs diverge. They do not establish the cause.

Counts include repeated observations and dependent formulas. The array comparisons include the affected anchors and separately record 14 differing spill child readings.

Replay the group with the following command.

```powershell
cargo xtask scenario --case ms-dep-arithmetic --case ms-dep-basis --case ms-dep-basisref --case ms-dep-cost --case ms-dep-dated --case ms-dep-digits --case ms-dep-endpoint --case ms-dep-factor --case ms-dep-first --case ms-dep-fraction --case ms-dep-halves --case ms-dep-life --case ms-dep-manual --case ms-dep-months --case ms-dep-ordinaryerror --case ms-dep-period --case ms-dep-rate --case ms-dep-recalc --case ms-dep-salvage --case ms-dep-second --case ms-dep-sixth --case ms-dep-spill --case ms-dep-split --case ms-dep-threshold --case ms-dep-window --out target/depreciation
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 25 workbooks and 210 states. Of 786 formula readings, 590 matched and 190 differed. DNA Calc refused 6 readings. A fresh Excel session reproduced all 210 states in 25 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / ROUND function](https://support.microsoft.com/en-us/excel/functions/round-function) | [ms-dep-arithmetic](ms-dep-arithmetic/scenario.json) | Multiply the rounded argument by one before using it for DB, VDB and the two dated functions. | 0 | 0 |
| [Microsoft / AMORLINC function](https://support.microsoft.com/en-us/excel/functions/amorlinc-function) | [ms-dep-basis](ms-dep-basis/scenario.json) | Supply NA() as the basis. Compare a negated cost with the same cost passed through a reference. | 0 | 4 |
| [Microsoft / AMORLINC function](https://support.microsoft.com/en-us/excel/functions/amorlinc-function) | [ms-dep-basisref](ms-dep-basisref/scenario.json) | Refer to a cell containing the basis error and then enter the error directly. Restore the reference. | 0 | 2 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-cost](ms-dep-cost/scenario.json) | Step down from a full normal remainder, then restore it. | 2 | 0 |
| [Microsoft / AMORLINC function](https://support.microsoft.com/en-us/excel/functions/amorlinc-function) | [ms-dep-dated](ms-dep-dated/scenario.json) | Change the sign of the rounded cost. Compare the first charge and the next one. | 8 | 0 |
| [Microsoft / ROUND function](https://support.microsoft.com/en-us/excel/functions/round-function) | [ms-dep-digits](ms-dep-digits/scenario.json) | Compare three rounding functions at successive negative digit counts before computing the first depreciation. | 4 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-endpoint](ms-dep-endpoint/scenario.json) | End just short of one period, exactly at one and one binary64 step later. Compare both switch settings. | 10 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-factor](ms-dep-factor/scenario.json) | Increase the factor through the first nonzero annual amount. Change it back after extending the period. | 8 | 0 |
| [Microsoft / DB function](https://support.microsoft.com/en-us/excel/functions/db-function) | [ms-dep-first](ms-dep-first/scenario.json) | Round the salvage value across the overflow boundary, then restore a finite value. | 2 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-fraction](ms-dep-fraction/scenario.json) | Move a fractional period past five, through the first disagreement and back. | 10 | 0 |
| [ExcelFinancialFunctions / Compatibility, VDB](https://fsprojects.github.io/ExcelFinancialFunctions/compatibility.html) | [ms-dep-halves](ms-dep-halves/scenario.json) | Compare one year with two half years at ordinary scale. Toggle the switch and vary the split. | 0 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-life](ms-dep-life/scenario.json) | Use a rounded lifetime in VDB. Extend an empty interval and shift the start. | 10 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-manual](ms-dep-manual/scenario.json) | Calculate readers, the new charge and readers again in manual mode. Compare sheet and workbook calculation. | 20 | 0 |
| [Microsoft / DB function](https://support.microsoft.com/en-us/excel/functions/db-function) | [ms-dep-months](ms-dep-months/scenario.json) | Move from a full first year to six months. Inspect the first, second and last charges. | 14 | 0 |
| [Microsoft / ROUND function](https://support.microsoft.com/en-us/excel/functions/round-function) | [ms-dep-ordinaryerror](ms-dep-ordinaryerror/scenario.json) | Supply an ordinary power error as the same arguments and return to a finite value. | 0 | 0 |
| [Microsoft / AMORDEGRC function](https://support.microsoft.com/en-us/excel/functions/amordegrc-function) | [ms-dep-period](ms-dep-period/scenario.json) | Compare a very large period with the overflow produced by changing one input. | 2 | 0 |
| [Microsoft / AMORLINC function](https://support.microsoft.com/en-us/excel/functions/amorlinc-function) | [ms-dep-rate](ms-dep-rate/scenario.json) | Give both functions the same rounded rate as the period changes. | 3 | 0 |
| [Microsoft / DB function](https://support.microsoft.com/en-us/excel/functions/db-function) | [ms-dep-recalc](ms-dep-recalc/scenario.json) | Calculate the rounded input, the two methods and the error readers in stages. Reverse the order on recovery. | 22 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-salvage](ms-dep-salvage/scenario.json) | Compare zero and nonzero salvage at the same late period, then switch to a first-period remainder. | 8 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-second](ms-dep-second/scenario.json) | Accumulate a normal first charge and a smaller second one. Move the end into the third year. | 8 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-sixth](ms-dep-sixth/scenario.json) | Step through the end of an eight-period life and return to period five. | 3 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-spill](ms-dep-spill/scenario.json) | Count and rescale the late charges in a DDB spill. Let the zero comparison control a second spill. | 15 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-split](ms-dep-split/scenario.json) | Compare the last interval with the difference of two cumulative amounts. Move the start across one year. | 22 | 0 |
| [Microsoft / DDB function](https://support.microsoft.com/en-us/excel/functions/ddb-function) | [ms-dep-threshold](ms-dep-threshold/scenario.json) | Move the cost across the last few representable values where the sixth charge changes. Compare a zero test and IF. | 15 | 0 |
| [Microsoft / VDB function](https://support.microsoft.com/en-us/excel/functions/vdb-function) | [ms-dep-window](ms-dep-window/scenario.json) | Change the start of a two-year window while leaving its end fixed. | 4 | 0 |

### Coupon boundaries at the limits of binary64

**One bit in a coupon rate can change a price from about 8.73 × 10^307 to 97.09 in Excel.** DNA Calc retains a very large price. Other schedules give a number in one engine and `#NUM!` in the other, in both directions. These are synthetic arithmetic stress tests with extremely large but finite inputs. The [ordinary-rate control](ms-cpdays-ordinary/scenario.json) agrees through the date changes.

[Exceljet](https://exceljet.net/functions/coupdays-function) explains how the containing period affects COUPDAYS. Microsoft documents [coupon counting](https://support.microsoft.com/en-us/excel/functions/coupnum-function), [PRICE per 100 face value](https://support.microsoft.com/en-us/excel/functions/price-function), [odd first periods](https://support.microsoft.com/en-us/excel/functions/oddfprice-function) and [duration as a weighted average](https://support.microsoft.com/en-us/excel/functions/duration-function). These sources describe the inputs and ordinary formulas. The limits below are measured. The initial sweeps also covered the [February warning in YEARFRAC](https://support.microsoft.com/en-us/excel/functions/yearfrac-function) and leap-year boundaries. We found no new difference in the day counts tested.

#### Price and the number of coupons

- [One remaining payment](ms-cpdays-edge/scenario.json) settles on 29 February 2024 and matures on 31 August. The yield is 0.06, frequency 2 and basis 0. At step 2 both engines agree at rate bits `7f847ae147ae147a`. At step 3 the next representable rate `7f847ae147ae147b` gives price bits `405845979c95204f` versus `7fdf1165e7254814`. At step 6 PRICE agrees again but DURATION and MDURATION diverge. Compare [quarterly](ms-cpdays-quarter/scenario.json), [annual](ms-cpdays-one/scenario.json) and [a settlement between coupon dates](ms-cpdays-offdate/scenario.json).
- [Five payments](ms-cpdays-edgefive/scenario.json) produce a PRICE mismatch at step 6. Excel gives `#NUM!` while DNA reports about 86.26. [Moving settlement](ms-cpdays-accrued/scenario.json) two days later gives a negative finite price in DNA. [Switching maturities](ms-cpdays-swap/scenario.json) toggles which calculation differs without editing the rate.
- At zero yield, [five payments](ms-cpdays-sum/scenario.json) give a price of 100 in Excel versus `#NUM!` in DNA at step 3. [Two payments](ms-cpdays-sumtwo/scenario.json) agree at their corresponding boundary. [Changing maturity one coupon at a time](ms-cpdays-redemption/scenario.json) shows that at six payments Excel returns exactly the zero-coupon price (about 83.7484), while DNA returns `#NUM!`. Going back to five restores agreement.
- Changing settlement from 28 February to [leap day](ms-cpdays-leap/scenario.json) reduces COUPNUM from six to five. The engines go from about −3.47 × 10^307 in Excel and `#NUM!` in DNA to agreement near 1.61 × 10^308. [Annual payments](ms-cpdays-annual/scenario.json) also give a negative price in Excel and an error in DNA. Quarterly payments agree in that test.
- In [the yield sweep](ms-cpdays-yield/scenario.json), a yield of 0.5 gives about 32.768 in Excel and `#NUM!` in DNA. At [a higher coupon and a yield of 2](ms-cpdays-discount/scenario.json), Excel gives `#NUM!` and DNA returns about 1.36 × 10^308.

#### Duration and irregular first periods

- [Five payments at zero yield](ms-cpdays-weighted/scenario.json) use adjacent rates near the largest finite double divided by 750. At rate bits `7f55d867c3ece2a4` both engines return 1.5. One step higher (`7f55d867c3ece2a5`), Excel gives about 4.17 × 10^−306 and DNA reports `#NUM!`. Compare [six payments](ms-cpdays-weightedsix/scenario.json), [powers of two](ms-cpdays-duration/scenario.json), [annual payments](ms-cpdays-durationannual/scenario.json) and [moving settlement](ms-cpdays-durationdate/scenario.json). [Literal and cell arguments](ms-cpdays-literal/scenario.json) reproduce the effect.
- With an [odd first period](ms-cpdays-odd/scenario.json) and a rate of `2^1016`, Excel opens with a negative finite price versus `#NUM!` in DNA. Moving to 1 March restores agreement and returning to 29 February recreates the difference. [A decimal rate](ms-cpdays-odddecimal/scenario.json) also produces a positive finite price versus an error. [Changing the first coupon](ms-cpdays-oddterms/scenario.json) tests the schedule separately.

#### Calculation and spill results

- [Manual mode](ms-cpdays-manual/scenario.json) calculates D1:D4 before refreshing the rate in B1. Both engines still read the old rate. After B1 and D1:D4 are calculated separately, the duration difference reaches the dependent comparison on its next calculation. Returning to the original rate and automatic calculation restores agreement.
- [MAP](ms-cpdays-map/scenario.json) runs the formulas over six exponents. The first values agree, but later elements differ. For example, COUNT(F1#) opens at 2 in Excel and 1 in DNA. The comparison counts the affected arrays at their anchors and separately records eight differing spill child readings. Counts include repeated observations and dependent formulas.

The [single and multiple payment paths](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/bond_core_family.rs#L357-L395), [duration sums](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/bond_core_family.rs#L925-L977) and [odd first price](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/odd_bond_family.rs#L457-L517) suggested these comparisons. The measurements do not establish which intermediate operation causes each difference.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-cpdays-accrued --case ms-cpdays-annual --case ms-cpdays-discount --case ms-cpdays-duration --case ms-cpdays-durationannual --case ms-cpdays-durationdate --case ms-cpdays-edge --case ms-cpdays-edgefive --case ms-cpdays-leap --case ms-cpdays-literal --case ms-cpdays-manual --case ms-cpdays-map --case ms-cpdays-odd --case ms-cpdays-odddecimal --case ms-cpdays-oddterms --case ms-cpdays-offdate --case ms-cpdays-one --case ms-cpdays-ordinary --case ms-cpdays-quarter --case ms-cpdays-redemption --case ms-cpdays-sum --case ms-cpdays-sumtwo --case ms-cpdays-swap --case ms-cpdays-weighted --case ms-cpdays-weightedsix --case ms-cpdays-yield --out target/cpdays
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 26 workbooks and 214 states. Of 1,575 formula readings, 1,408 matched and 167 differed. A fresh Excel session reproduced all 214 states in 26 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-accrued](ms-cpdays-accrued/scenario.json) | Settle two days after the coupon date. Compare the price and the elapsed coupon days. | 2 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-annual](ms-cpdays-annual/scenario.json) | Compare annual and semiannual coupons around the leap day. | 2 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-discount](ms-cpdays-discount/scenario.json) | Increase the discount rate until one engine gives a finite price, then restore it. | 2 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-duration](ms-cpdays-duration/scenario.json) | Increase and restore the coupon exponent. Compare duration, modified duration and a small-value test. | 6 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-durationannual](ms-cpdays-durationannual/scenario.json) | Compare annual and semiannual duration with the same exponent. | 2 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-durationdate](ms-cpdays-durationdate/scenario.json) | Move settlement to the eve of a coupon, then onto it. Return to the start. | 15 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-edge](ms-cpdays-edge/scenario.json) | Pass adjacent binary64 values around two rate thresholds, with a single semiannual coupon. | 8 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-edgefive](ms-cpdays-edgefive/scenario.json) | Repeat the semiannual threshold test with five coupons remaining. | 1 | 0 |
| [Microsoft / COUPNUM function](https://support.microsoft.com/en-us/excel/functions/coupnum-function) | [ms-cpdays-leap](ms-cpdays-leap/scenario.json) | Cross the leap-day coupon and move back. Compare the price and the number of remaining coupons. | 2 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-literal](ms-cpdays-literal/scenario.json) | Compare a rate supplied inline with the same power read through a cell. | 24 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-manual](ms-cpdays-manual/scenario.json) | Calculate the results before the rate, then the rate, results and readers separately. Follow with workbook and sheet calculation. | 14 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-map](ms-cpdays-map/scenario.json) | Spill the four functions over six powers. Replace individual exponents and shorten the schedule. | 15 | 0 |
| [Microsoft / ODDFPRICE function](https://support.microsoft.com/en-us/excel/functions/oddfprice-function) | [ms-cpdays-odd](ms-cpdays-odd/scenario.json) | Move settlement from the leap day to March and back with an irregular first period. | 8 | 0 |
| [Microsoft / ODDFPRICE function](https://support.microsoft.com/en-us/excel/functions/oddfprice-function) | [ms-cpdays-odddecimal](ms-cpdays-odddecimal/scenario.json) | Use a decimal coupon rate. Compare regular and odd first periods across the same threshold. | 3 | 0 |
| [Microsoft / ODDFPRICE function](https://support.microsoft.com/en-us/excel/functions/oddfprice-function) | [ms-cpdays-oddterms](ms-cpdays-oddterms/scenario.json) | Change the first coupon date and compare interest periods of different lengths. | 10 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-offdate](ms-cpdays-offdate/scenario.json) | Keep one coupon and move settlement between dates. Check whether the accrued fraction changes the result. | 6 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-one](ms-cpdays-one/scenario.json) | Use a single annual coupon and compare price with both duration measures. | 2 | 0 |
| [Microsoft / COUPNUM function](https://support.microsoft.com/en-us/excel/functions/coupnum-function) | [ms-cpdays-ordinary](ms-cpdays-ordinary/scenario.json) | Use an ordinary coupon and repeat month-end and coupon-count changes. | 0 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-quarter](ms-cpdays-quarter/scenario.json) | Repeat with a single quarterly coupon. Include the quarter scale. | 14 | 0 |
| [Microsoft / COUPNUM function](https://support.microsoft.com/en-us/excel/functions/coupnum-function) | [ms-cpdays-redemption](ms-cpdays-redemption/scenario.json) | Increase maturity by one coupon at a time. Compare with the price at a zero coupon rate. | 3 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-sum](ms-cpdays-sum/scenario.json) | Move the coupon rate by one bit around the maximum divided by 250 with five payments. | 2 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-sumtwo](ms-cpdays-sumtwo/scenario.json) | Use the corresponding boundary for two payments. Check the price and comparison. | 0 | 0 |
| [Microsoft / COUPNUM function](https://support.microsoft.com/en-us/excel/functions/coupnum-function) | [ms-cpdays-swap](ms-cpdays-swap/scenario.json) | Keep the rate fixed and move between one and two remaining coupons. | 10 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-weighted](ms-cpdays-weighted/scenario.json) | Test adjacent rates near the largest double divided by 750 with five payments. | 6 | 0 |
| [Microsoft / DURATION function](https://support.microsoft.com/en-us/excel/functions/duration-function) | [ms-cpdays-weightedsix](ms-cpdays-weightedsix/scenario.json) | Add a payment and move through the corresponding weighted sum boundary one bit at a time. | 6 | 0 |
| [Microsoft / PRICE function](https://support.microsoft.com/en-us/excel/functions/price-function) | [ms-cpdays-yield](ms-cpdays-yield/scenario.json) | Vary the discount rate with a fixed sample of five coupons. | 4 | 0 |

### When the same rank or match mode selects a different result

When a formula reads its ranks from two cells, **writing the same value back can change a fixed array**. Hiding an already hidden row or reapplying an unchanged filter can do the same. Full calculation reverses the change in Excel. No circular references, counters or volatile clock formulas are needed.

[Microsoft's AGGREGATE guide](https://support.microsoft.com/en-us/excel/functions/aggregate-function) maps 14 through 19 to order statistics. [Implicit intersection](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) describes matching a range to the caller's row or column and choosing the top left of a value array. [Charles Williams](https://decisionmodels.com/calcsecretsi.htm) describes repeated filtering and the effect of hiding rows in Excel 2003. The measurements below concern current Windows Excel. The sources suggested the questions. They do not predict these transitions.

#### A fixed result that changes on recalculation

- [Same value](ms-rankcut-same/scenario.json) uses `=AGGREGATE(14,6,A1:A3,B2:B3)` in D2:D4 with sample 2, 5, 8 and ranks 1, 2. At open both engines show 8, 8, 8. Editing an unrelated cell leaves them alone. At step 2 writing **2 over 2** in B3 gives 8, 5, `#VALUE!` in Excel. DNA Calc retains 8, 8, 8. F2 sums the numeric outputs, giving 13 versus 24 (binary64 `402a000000000000` versus `4038000000000000`). Ordinary calculation leaves the difference. Full calculation at step 5 restores agreement. Writing 8 over 8 in A3 reproduces it.
- [Changing a rank](ms-rankcut-fixed/scenario.json) gives 8, 2, `#VALUE!` after B3 becomes 3. Both ordinary and sheet calculation preserve that result. Full calculation and rebuild restore repeated values. [An exact fit](ms-rankcut-aligned/scenario.json) still changes the second cell. [Horizontal ranks](ms-rankcut-horizontal/scenario.json) and [a rectangle](ms-rankcut-block/scenario.json) already differ at open. Excel repeats 8, while DNA gives `#VALUE!` throughout. After a rank edit, Excel uses separate positions and returns `#VALUE!` beyond the available ranks.
- With [ranks converted to values](ms-rankcut-fixedvalues/scenario.json) and [LARGE directly](ms-rankcut-large/scenario.json), both engines use the two ranks and pad the extra cell with `#N/A`. For [inclusive](ms-rankcut-inc/scenario.json) and [exclusive](ms-rankcut-exc/scenario.json) percentiles rewriting 0.75 changes D3 from 3.5 to 6.5 and from 2 to 8 respectively in Excel. DNA keeps the first result in each pair. [Equal formulas and constants](ms-rankcut-replace/scenario.json) reproduce the switch on replacing a rank or a sample value.
- [Manual calculation](ms-rankcut-scopes/scenario.json), [targeting the array](ms-rankcut-target/scenario.json), [range calculation in automatic mode](ms-rankcut-autorange/scenario.json) and [switching to automatic](ms-rankcut-automatic/scenario.json) separate the array from the formulas that read it. In the manual test, step 7 recalculates D2:D4 to three 5s. F2 still shows 7 in Excel until step 8 brings it to 15. Calculating only the target immediately after the manual edit gives agreement throughout. In automatic mode, range and row-major calculation leave the difference in place.

#### Hide, show and reapply

- [Hide](ms-rankcut-hide/scenario.json) removes 8 from the visible data. With option 7 Excel changes to 5, 2, `#VALUE!` and DNA shows three 5s. Full calculation gives three 5s in Excel too. **Hiding the same row again** at step 3 recreates the difference. Showing the row restores 8, 5, `#VALUE!`. A second Show after full calculation does not repeat the transition.
- [Option 6](ms-rankcut-include/scenario.json) includes the hidden value. Hiding the row still changes the Excel array to 8, 5, `#VALUE!`. [Filtering and reapplying](ms-rankcut-filter/scenario.json) also restores the difference after a full calculation, even [with option 6](ms-rankcut-includefilter/scenario.json). In manual mode, [Hide](ms-rankcut-manualhide/scenario.json) and [AutoFilter](ms-rankcut-manualfilter/scenario.json) first diverge on the following workbook calculation at step 3.
- [Hiding](ms-rankcut-hidedata/scenario.json) or [filtering](ms-rankcut-filterdata/scenario.json) just the data produces the same transition even when the rank cells and results are well below the list. [Hiding the second rank row](ms-rankcut-hiderank/scenario.json) changes the result with the sample still visible. [Hiding the fourth rank cell](ms-rankcut-rankonly/scenario.json) reaches below **both** the sample and the entire output. Only three results fit in the target. Excel changes from 8, 8, 8 to 8, 5, 2 and the sum falls to 15. DNA keeps 24. [Hiding just the last result row](ms-rankcut-hideresult/scenario.json) has no such effect.
- [An unused row](ms-rankcut-outside/scenario.json), [the rank reference through INDEX](ms-rankcut-index/scenario.json) and [an outer IFERROR](ms-rankcut-iferror/scenario.json) give agreement.

#### Which rank a single formula reads

- [Unmodified sample](ms-rankcut-range/scenario.json) gives `#VALUE!`, 8, 5 at D1, D2 and D3. [Add zero to the sample](ms-rankcut-rank/scenario.json) and Excel now gives three 8s. DNA still picks the rank by row. Changing the second rank alone leaves these Excel results unchanged. Changing the first rank changes all three. [Explicit @](ms-rankcut-at/scenario.json) and [converting the ranks to values](ms-rankcut-computed/scenario.json) distinguish intersection from spilling.
- [Same text, different entry](ms-rankcut-entry/scenario.json) first enters the expression with Formula and then Formula2. At step 4 D1 changes from `#VALUE!` to 8 in Excel alone. Entering through Formula again restores agreement. [Plain data](ms-rankcut-entries/scenario.json) agrees throughout. [Copy](ms-rankcut-copy/scenario.json) starts aligned and first differs at the destination on step 1.
- [SORT and FILTER](ms-rankcut-sorted/scenario.json) return the same ordered data at open. FILTER changes the selected rank. Even [a sequence in the unused IF branch](ms-rankcut-branch/scenario.json) can matter. Compare [percentiles](ms-rankcut-percent/scenario.json), [rank and sample errors](ms-rankcut-errors/scenario.json), [function changes](ms-rankcut-codes/scenario.json) and [visibility](ms-rankcut-visibility/scenario.json). In the error case, setting the first rank to `#N/A` at step 2 makes Excel return `#VALUE!` for both options, while DNA still reads the second rank and returns `#DIV/0!` or 5.
- The effect extends to [horizontal ranks](ms-rankcut-across/scenario.json), [TAKE](ms-rankcut-take/scenario.json), [a range that grows](ms-rankcut-dynamic/scenario.json) and [unblocking a spill](ms-rankcut-blocked/scenario.json). Supplying [two function numbers](ms-rankcut-functions/scenario.json) or [two options](ms-rankcut-options/scenario.json) also changes spill children. With functions 14 and 15 the spill at F3 opens with 8, 2 versus 5, 5.

#### The same trigger in MATCH

- [MATCH in a fixed array](ms-rankcut-matchfixed/scenario.json) looks for 6 among 2, 5, 8. The match types are 1 and 0. At open both engines give 2, 2, 2. Rewriting the existing zero at step 1 yields 2, `#N/A`, `#REF!` in Excel while DNA retains three 2s. Full calculation restores agreement. [Adding zero to the modes](ms-rankcut-matchvalues/scenario.json) makes both engines evaluate each mode and pad with `#N/A`.
- [Calculated lookup data](ms-rankcut-match/scenario.json) gives 2 in D1 and D3 in Excel versus `#REF!` and `#N/A` in DNA. [Direct data](ms-rankcut-matchdirect/scenario.json) agrees. Compare [changing entry method](ms-rankcut-matchentry/scenario.json), [changing modes in manual calculation](ms-rankcut-matchmanual/scenario.json), [multiple lookup keys](ms-rankcut-matchkeys/scenario.json) and [XMATCH](ms-rankcut-xmatch/scenario.json). In the XMATCH control mode 1 asks for an exact match or the next larger value.

#### Evidence and boundaries

[Microsoft's entry rules](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) distinguish Formula from Formula2 and explain why Excel can save some Formula2 expressions as ordinary formulas. The [driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L216-L221) uses those properties for `type` and `formula`. In the saved worksheet XML the SORT case and the direct sample use ordinary formulas. FILTER and the sample with zero added have single-cell array records with cell metadata. The fixed tests retain their specified array rectangles. [AGGREGATE's rank reader](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/subtotal.rs#L379-L411) and [MATCH's mode reader](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/catalogue/lookup.rs#L1355-L1378) both use the caller to intersect a range. These are pointers for investigation.

The initial search covered [PERCENTRANK precision](https://exceljet.net/functions/percentrank.exc-function), [PERCENTILE.EXC boundaries](https://support.microsoft.com/en-us/excel/functions/percentile-exc-function) and [a report about FALSE and zero in RANK](https://stackoverflow.com/questions/74649593/rank-eq-and-rank-avg-seem-to-have-a-bug). The exploratory books matched on those probes, including ties and adjacent binary64 inputs. Excel rejected direct calculated samples such as `RANK.AVG(B1,SORT(A1:A5))` at entry in a pilot. That rejection is excluded. The counts include all steps and downstream formulas. A further 28 of 89 readings of spill children differ in three of the same workbooks. These counts measure repeated observations of the behaviours above.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-rankcut-across --case ms-rankcut-aligned --case ms-rankcut-at --case ms-rankcut-automatic --case ms-rankcut-autorange --case ms-rankcut-block --case ms-rankcut-blocked --case ms-rankcut-branch --case ms-rankcut-codes --case ms-rankcut-computed --case ms-rankcut-copy --case ms-rankcut-dynamic --case ms-rankcut-entries --case ms-rankcut-entry --case ms-rankcut-errors --case ms-rankcut-exc --case ms-rankcut-filter --case ms-rankcut-filterdata --case ms-rankcut-fixed --case ms-rankcut-fixedvalues --case ms-rankcut-functions --case ms-rankcut-hide --case ms-rankcut-hidedata --case ms-rankcut-hiderank --case ms-rankcut-hideresult --case ms-rankcut-horizontal --case ms-rankcut-iferror --case ms-rankcut-inc --case ms-rankcut-include --case ms-rankcut-includefilter --case ms-rankcut-index --case ms-rankcut-large --case ms-rankcut-manualfilter --case ms-rankcut-manualhide --case ms-rankcut-match --case ms-rankcut-matchdirect --case ms-rankcut-matchentry --case ms-rankcut-matchfixed --case ms-rankcut-matchkeys --case ms-rankcut-matchmanual --case ms-rankcut-matchvalues --case ms-rankcut-options --case ms-rankcut-outside --case ms-rankcut-percent --case ms-rankcut-range --case ms-rankcut-rank --case ms-rankcut-rankonly --case ms-rankcut-replace --case ms-rankcut-same --case ms-rankcut-scopes --case ms-rankcut-sorted --case ms-rankcut-take --case ms-rankcut-target --case ms-rankcut-visibility --case ms-rankcut-xmatch --out target/rankcut
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 55 workbooks and 500 states. Of 2,608 formula readings, 1,829 matched and 779 differed. A fresh Excel session reproduced all 500 states in 55 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-across](ms-rankcut-across/scenario.json) | Put the ranks across a row. Read from the second column and outside the rank columns. | 10 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-aligned](ms-rankcut-aligned/scenario.json) | Fit two results exactly to the two rank cells. | 6 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-at](ms-rankcut-at/scenario.json) | Explicitly intersect the rank reference before passing it to AGGREGATE. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-automatic](ms-rankcut-automatic/scenario.json) | Switch back to automatic after editing a rank. Repeat with the original value. | 20 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-autorange](ms-rankcut-autorange/scenario.json) | After the automatic update, calculate only the array and then only its readers. | 30 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-block](ms-rankcut-block/scenario.json) | Read ranks from a two by two block into a larger legacy array. | 56 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-rankcut-blocked](ms-rankcut-blocked/scenario.json) | Unblock a spill of ranks. Read it with a direct and a calculated sample. | 15 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-branch](ms-rankcut-branch/scenario.json) | Leave AGGREGATE unchanged in the selected branch. Switch to a two-row sequence and back. | 10 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-codes](ms-rankcut-codes/scenario.json) | Change the aggregate from LARGE to SUM, SMALL and quartiles. Compare error and visibility options. | 40 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-computed](ms-rankcut-computed/scenario.json) | Turn the ranks into values by adding zero. Check the spill and its total. | 0 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-copy](ms-rankcut-copy/scenario.json) | Copy two formulas with absolute references to other rows. Compare the unmodified and calculated samples. | 16 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-dynamic](ms-rankcut-dynamic/scenario.json) | Grow and shrink the rank reference using INDEX as the end of a range. | 6 | 0 |
| [Microsoft / Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-rankcut-entries](ms-rankcut-entries/scenario.json) | Repeat the entry sequence with an unmodified sample range. | 0 | 0 |
| [Microsoft / Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-rankcut-entry](ms-rankcut-entry/scenario.json) | Use Formula and Formula2 for the same expression and type it again to restore the original behaviour. | 12 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-errors](ms-rankcut-errors/scenario.json) | Put a sample error and a rank error in different cells. Compare options 4 and 6. | 15 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-exc](ms-rankcut-exc/scenario.json) | Use exclusive percentiles with the same ranks and calculation sequence. | 25 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-filter](ms-rankcut-filter/scenario.json) | Filter the largest value out and reapply the same criterion before and after editing a key. | 25 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-filterdata](ms-rankcut-filterdata/scenario.json) | Filter only the sample rows. Reapply and then clear the filter. | 12 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-fixed](ms-rankcut-fixed/scenario.json) | Put a two-cell reference in the rank slot of a three-cell legacy array. Compare ordinary, sheet, full and rebuild calculation. | 20 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-fixedvalues](ms-rankcut-fixedvalues/scenario.json) | Convert the ranks to values inside the same legacy formula. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-functions](ms-rankcut-functions/scenario.json) | Supply two function numbers. Read the resulting largest and smallest values through the spill. | 22 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-hide](ms-rankcut-hide/scenario.json) | Repeat Hide and Show after full calculation. Exclude hidden data. | 15 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-hidedata](ms-rankcut-hidedata/scenario.json) | Hide a sample row entirely outside the ranks and output. Repeat after full calculation. | 12 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-hiderank](ms-rankcut-hiderank/scenario.json) | Hide the second rank row, outside the sample. Repeat after full calculation. | 12 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-hideresult](ms-rankcut-hideresult/scenario.json) | Hide only the third result row beside an empty rank cell. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-horizontal](ms-rankcut-horizontal/scenario.json) | Read a row of ranks into a wider and taller array. | 38 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-iferror](ms-rankcut-iferror/scenario.json) | Wrap the aggregate in IFERROR. Count the numeric cells after repeated Hide and Show. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-inc](ms-rankcut-inc/scenario.json) | Set the second percentile to its current value. Compare range, full and rebuild calculation. | 25 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-include](ms-rankcut-include/scenario.json) | Repeat the same visibility commands with an option that includes hidden data. | 15 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-includefilter](ms-rankcut-includefilter/scenario.json) | Reapply the same criterion with option 6, which ignores errors and includes filtered data here. | 25 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-index](ms-rankcut-index/scenario.json) | Return the same rank range through INDEX and repeat the visibility commands. | 0 | 0 |
| [Microsoft / LARGE function](https://support.microsoft.com/en-us/excel/functions/large-function) | [ms-rankcut-large](ms-rankcut-large/scenario.json) | Call LARGE directly with the same ranks and output range. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-manualfilter](ms-rankcut-manualfilter/scenario.json) | Filter in manual mode, reapply and remove the filter. Compare workbook and sheet calculation. | 15 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-manualhide](ms-rankcut-manualhide/scenario.json) | Hide and show the largest value in manual mode. Calculate at three scopes. | 10 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-match](ms-rankcut-match/scenario.json) | Give MATCH an approximate mode and an exact mode. Change the key, each mode and an error. | 23 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchdirect](ms-rankcut-matchdirect/scenario.json) | Repeat the key and mode edits with an unmodified lookup range. | 0 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchentry](ms-rankcut-matchentry/scenario.json) | Enter MATCH with Formula and Formula2, then return to Formula. | 14 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchfixed](ms-rankcut-matchfixed/scenario.json) | Use MATCH with a fixed three-cell destination. Rewrite the existing exact mode, then calculate fully. | 19 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchkeys](ms-rankcut-matchkeys/scenario.json) | Supply two lookup keys and two match modes. Check the spill children. | 23 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchmanual](ms-rankcut-matchmanual/scenario.json) | Refresh the match cells and their readers after mode changes in manual calculation. | 29 | 0 |
| [Microsoft / MATCH function](https://support.microsoft.com/en-us/excel/functions/match-function) | [ms-rankcut-matchvalues](ms-rankcut-matchvalues/scenario.json) | Change the fixed formula to use mode values instead of a reference. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-options](ms-rankcut-options/scenario.json) | Supply two options. Hide the largest item and clear the error that replaces it. | 9 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-outside](ms-rankcut-outside/scenario.json) | Hide and show a row beyond the inputs and results. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-percent](ms-rankcut-percent/scenario.json) | Read inclusive and exclusive percentiles at two positions and compare scalar percentiles. | 26 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-range](ms-rankcut-range/scenario.json) | Use the unmodified range with identical ranks, formulas in the same rows and the same edits. | 0 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-rank](ms-rankcut-rank/scenario.json) | Select the largest value with a two-cell rank. Add zero to the sample and edit each rank separately. | 28 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-rankonly](ms-rankcut-rankonly/scenario.json) | Hide a rank row below the whole result. Repeat after full calculation. | 9 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-replace](ms-rankcut-replace/scenario.json) | Replace a constant rank or sample with an equal formula, then change back. | 20 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-same](ms-rankcut-same/scenario.json) | Write the existing rank again, with edits outside the calculation before and after. | 20 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-scopes](ms-rankcut-scopes/scenario.json) | In manual mode calculate the workbook and sheet after edits, then the array and readers separately. | 28 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-sorted](ms-rankcut-sorted/scenario.json) | Compare SORT and FILTER returning the same ordered sample. Change a rank and the largest value. | 14 | 0 |
| [Microsoft / Implicit intersection operator](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) | [ms-rankcut-take](ms-rankcut-take/scenario.json) | Pass the rank range through TAKE. Compare a single selected row with two rows. | 6 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-target](ms-rankcut-target/scenario.json) | Calculate just the edited array in manual mode and read its dependents before ordinary calculation. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-rankcut-visibility](ms-rankcut-visibility/scenario.json) | Compare ranks on filtered and hidden data with a raw reference and an expression. | 4 | 0 |
| [Microsoft / XMATCH function](https://support.microsoft.com/en-us/excel/functions/xmatch-function) | [ms-rankcut-xmatch](ms-rankcut-xmatch/scenario.json) | Compare a spill of XMATCH modes with the same sample and key edits. | 0 | 0 |

### Fixed arrays, indexed subtotals and row-major calculation

Microsoft describes [clipping and padding in Ctrl+Shift+Enter arrays](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-vs-legacy-cse-array-formulas) and says [INDEX can return a value or reference](https://support.microsoft.com/en-us/excel/functions/index-function). Exceljet shows [a selector wrapped in N and IF](https://exceljet.net/formulas/return-array-with-index-function) and [a visibility test using SUBTOTAL and OFFSET](https://exceljet.net/formulas/count-visible-rows-with-criteria). The comparisons below use our own fixed rectangles, edits and calculation sequences. State 0 is the reopened book. Later state numbers count steps from 1.

#### What reaches the outer function

- [Sum](ms-csefit-sum/scenario.json) puts `=SUM(INDEX(A1:A3,{1;2;3}))` in D1:D3 with inputs 1, 2 and 4. Excel opens with 1, 2, 4. DNA Calc repeats 7. D1 differs at the bit level (`3ff0000000000000` versus `401c000000000000`) and F1 totals 7 versus 21. A division error in A2 affects just D2 in Excel and all three outputs in DNA. Even [one fixed cell](ms-csefit-one/scenario.json) gives 1 versus 7. The [dynamic formula](ms-csefit-dynamic/scenario.json) agrees.
- [Shape](ms-csefit-shape/scenario.json) repeats the Excel column across the target, pads the extra row with `#N/A` and clips a short target to 1, 2. DNA fills both rectangles with 7. [Complete rows and columns](ms-csefit-rows/scenario.json) and [perpendicular selectors](ms-csefit-matrix/scenario.json) distinguish a separate sum per selection from one total for the rectangle. Excel sums the six cells in the latter output to 77 versus 462 in DNA.
- Adding zero [after INDEX](ms-csefit-outside/scenario.json) gives agreement. Adding it [inside INDEX](ms-csefit-inside/scenario.json) does not. In the [selector test](ms-csefit-coerce/scenario.json) N or IF alone leaves the difference. Nesting IF inside N gives three 7s in both engines, as does [SUMPRODUCT](ms-csefit-sumproduct/scenario.json). [MAX, PRODUCT and STDEV.S](ms-csefit-reductions/scenario.json), [OFFSET, INDIRECT and CHOOSE](ms-csefit-sources/scenario.json) and [XLOOKUP with changing keys](ms-csefit-lookup/scenario.json) probe the boundary with other functions. For example, STDEV.S opens with `#DIV/0!` versus 1.5275252316519468. OFFSET and INDIRECT separate the inputs in Excel, while CHOOSE gives 7 in both engines.
- [Reference identity](ms-csefit-coordinate/scenario.json), [blank and criteria tests](ms-csefit-blank/scenario.json) and [formula inspection](ms-csefit-formula/scenario.json) distinguish references from values even without a sum. Excel reads row 3 and `$A$3` at D1 and E1 while DNA gives `#VALUE!` for both. Replacing a constant 2 by `=1+1` changes the status and text in Excel without changing the value.

#### Visibility and calculation order

- [Visible rows](ms-csefit-visible/scenario.json) uses `=SUBTOTAL(109,INDEX(B2:B4,{1;2;3}))`. Excel opens with 1, 2, 4 and returns 1, 0, 4 after hiding row 3. DNA returns three `#VALUE!` errors throughout. After filtering, editing A3 leaves the total at 5 in Excel until reapplication brings it back to 7. Both engines ignore the nested subtotals in H2. The dynamic expression gives `#VALUE!` in both. [OFFSET](ms-csefit-offset/scenario.json) agrees through hide, show, filter, edit, reapply and removal.
- [Codes and options](ms-csefit-codes/scenario.json) contrasts manual hiding with AutoFilter. For the middle row Excel gives 0, 2, 0, 2 after hiding and 0, 0, 0, 2 after filtering, in order of SUBTOTAL 109 and 9 then AGGREGATE options 1 and 4. [Error on the hidden row](ms-csefit-hiddenerror/scenario.json), [zero and out-of-range positions](ms-csefit-indices/scenario.json) and [scalar, array and calculated arguments](ms-csefit-arguments/scenario.json) vary what the reference covers. In Excel hiding suppresses the division error, zero selects the whole column of inputs and position 4 gives `#REF!` only at that position. Scalar `2` works in both engines. Changing it to `{2}` gives Excel 2 versus DNA `#VALUE!` at open.
- In [manual mode](ms-csefit-manual/scenario.json) hide row 3 and change B3 to 15. At step 5 ordinary range calculation gives 1, 0, 4 in Excel while H1 still holds 7. Calculating H1 at step 6 gives 5. [Row-major calculation](ms-csefit-rowmajor/scenario.json) at step 5 instead gives three errors, temporarily matching DNA. After showing the row and calculating at step 8 Excel totals 20. [Manual OFFSET](ms-csefit-manualoffset/scenario.json) matches throughout.
- [No edit is needed](ms-csefit-ordered/scenario.json). At step 2 in manual mode Excel changes 1, 2, 4 to three 7s. Refreshing the readers gives 21, ordinary range calculation restores the three individual values and refreshing the readers restores 7. [SUBTOTAL on visible rows](ms-csefit-orderedsub/scenario.json) makes the same transition to errors and back. In [automatic mode](ms-csefit-auto/scenario.json) even two row-major calls leave the Excel array at 1, 2, 4. When [the range includes the readers](ms-csefit-scope/scenario.json) in manual mode, step 3 leaves H1 at 7 versus 21 while both arrays have three 12s. [INDEX alone](ms-csefit-direct/scenario.json) and [SUM alone](ms-csefit-plain/scenario.json) agree throughout. Microsoft describes [row-major traversal](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder). These changes in the array itself are experimental observations. The [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L276-L277) invokes the two range methods separately. These tests calculate whole arrays. Excel rejected attempts to calculate only part of one in a separate pilot.

#### Which cell supplies the position

- [Implicit coordinates](ms-csefit-position/scenario.json) compare ROW and COLUMN with explicit references. In [addresses](ms-csefit-coords/scenario.json), F1 reads `F1` in Excel and `E1` in DNA. [Switching axes](ms-csefit-switch/scenario.json) moves the first difference from F1 to E2. [Explicit vectors](ms-csefit-explicit/scenario.json) agree.
- [Position as an index](ms-csefit-selector/scenario.json) returns 10 in F1 and `#REF!` in G1 in Excel against 1 in both in DNA. [Branch selection](ms-csefit-branch/scenario.json) gives 20 versus 2 at E2. [Text and offset references](ms-csefit-textref/scenario.json) give Excel errors even at the first position.

#### Reading the fixed extent

- Microsoft describes [the spill operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) for dynamic arrays. In [the fixed case](ms-csefit-hash/scenario.json) Excel sums `D1#` to 60, as for D1:D3. DNA refuses the anchor read. This is separate from a worksheet error. Both return `#REF!` from D2#. With [one output cell](ms-csefit-single/scenario.json) both engines read 10. For [a reference via text](ms-csefit-indirect/scenario.json) Excel gives `#REF!` and DNA refuses. Clearing the target and entering the formula dynamically removes the direct refusal.
- [Resizing the source](ms-csefit-resize/scenario.json) and [copying part of the result](ms-csefit-copy/scenario.json) test which cells count toward the extent. Excel reports three rows even for one repeated value, two values padded with `#N/A` or four clipped to three. The dynamic version grows to four. Copying one cell agrees. Copying two makes `ROWS(K1#)` read 2 in Excel at step 2 and triggers the refusal in DNA until the copy is cleared.

The [legacy array roles](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/recalc.rs#L4226-L4238), [fixed-area fill rules](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/spill.rs#L191-L221) and [fixed extent marked unmodelled](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-engine/src/read.rs#L3234-L3245) suggested these probes. The saved XML confirms the fixed ranges, including one-cell arrays. The counts below include repeated readings of the same condition.

Replay this group with the following command.

```powershell
cargo xtask scenario --case ms-csefit-arguments --case ms-csefit-auto --case ms-csefit-blank --case ms-csefit-branch --case ms-csefit-codes --case ms-csefit-coerce --case ms-csefit-coordinate --case ms-csefit-coords --case ms-csefit-copy --case ms-csefit-direct --case ms-csefit-dynamic --case ms-csefit-explicit --case ms-csefit-formula --case ms-csefit-hash --case ms-csefit-hiddenerror --case ms-csefit-indices --case ms-csefit-indirect --case ms-csefit-inside --case ms-csefit-lookup --case ms-csefit-manual --case ms-csefit-manualoffset --case ms-csefit-matrix --case ms-csefit-offset --case ms-csefit-one --case ms-csefit-ordered --case ms-csefit-orderedsub --case ms-csefit-outside --case ms-csefit-plain --case ms-csefit-position --case ms-csefit-reductions --case ms-csefit-resize --case ms-csefit-rowmajor --case ms-csefit-rows --case ms-csefit-scope --case ms-csefit-selector --case ms-csefit-shape --case ms-csefit-single --case ms-csefit-sources --case ms-csefit-sum --case ms-csefit-sumproduct --case ms-csefit-switch --case ms-csefit-textref --case ms-csefit-visible --out target/legacy-index
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 43 workbooks and 341 states. Of 2,633 formula readings, 1,244 matched and 1373 differed. DNA Calc refused 16 readings. A fresh Excel session reproduced all 341 states in 43 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-arguments](ms-csefit-arguments/scenario.json) | Compare a scalar selector, a one-item array and an array input made by adding zero. | 18 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-auto](ms-csefit-auto/scenario.json) | Repeat row-major calculation in automatic mode, then edit the middle input and repeat. | 45 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-blank](ms-csefit-blank/scenario.json) | Count blank, numeric and matching inputs one position at a time. Distinguish empty text from a cleared cell. | 84 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-branch](ms-csefit-branch/scenario.json) | Choose a different source range below the first row. | 42 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-codes](ms-csefit-codes/scenario.json) | Compare codes 9 and 109 and two AGGREGATE options on hidden rows and filtered rows. | 84 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-coerce](ms-csefit-coerce/scenario.json) | Wrap the INDEX selector in N alone, IF alone and both together. | 36 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-coordinate](ms-csefit-coordinate/scenario.json) | Read row number, address and reference identity from a reordered vector with a repeated position. | 60 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-coords](ms-csefit-coords/scenario.json) | Read the address of each cell in the output. | 24 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-csefit-copy](ms-csefit-copy/scenario.json) | Copy one result and then a column of results into fresh cells. Recalculate after an edit. | 0 | 2 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-direct](ms-csefit-direct/scenario.json) | Use INDEX without SUM under the same calculation sequence. | 0 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-dynamic](ms-csefit-dynamic/scenario.json) | Use the same SUM expression in a dynamic formula instead of a fixed array. | 0 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-explicit](ms-csefit-explicit/scenario.json) | Switch between explicit row and column vectors. | 0 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-formula](ms-csefit-formula/scenario.json) | Look up formula status and text at the selected positions. Replace a constant with an equal-valued formula. | 54 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-csefit-hash](ms-csefit-hash/scenario.json) | Read a fixed array at its top left and one row below. Clear it and enter the same formula as a spill. | 0 | 2 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-hiddenerror](ms-csefit-hiddenerror/scenario.json) | Hide and restore a row containing a division error. Change the selector to omit that row. | 33 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-indices](ms-csefit-indices/scenario.json) | Include zero for the entire range and an invalid row alongside valid positions. | 30 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-csefit-indirect](ms-csefit-indirect/scenario.json) | Compare direct and text references to the same top left cell before and after changing to a spill. | 0 | 4 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-inside](ms-csefit-inside/scenario.json) | Add zero to the source inside INDEX. Compare with adding zero to the result. | 20 | 0 |
| [Microsoft / Dynamic arrays and legacy CSE formulas](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-vs-legacy-cse-array-formulas) | [ms-csefit-lookup](ms-csefit-lookup/scenario.json) | Change the key order for XLOOKUP. Compare a legacy result with its dynamic counterpart. | 17 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-manual](ms-csefit-manual/scenario.json) | Hide row 3 and edit it in manual mode. Calculate the array normally and then its readers. | 60 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-manualoffset](ms-csefit-manualoffset/scenario.json) | Calculate the OFFSET version and its readers separately after editing a hidden row. | 0 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-matrix](ms-csefit-matrix/scenario.json) | Select rows and columns with perpendicular vectors and change one input. | 35 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-offset](ms-csefit-offset/scenario.json) | Replace the indexed references by three single-cell offsets. Perform the same visibility changes. | 0 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-one](ms-csefit-one/scenario.json) | Use a one-cell legacy array and change only the second input. | 6 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-ordered](ms-csefit-ordered/scenario.json) | Calculate the indexed sum in row order before and after editing a precedent. Refresh readers separately. | 62 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-orderedsub](ms-csefit-orderedsub/scenario.json) | Calculate indexed subtotals in row order with all rows visible. Check range and workbook recovery. | 62 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-outside](ms-csefit-outside/scenario.json) | Add zero after INDEX and compare the fixed and dynamic forms. | 0 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-plain](ms-csefit-plain/scenario.json) | Use SUM without INDEX under the same calculation sequence. | 0 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-position](ms-csefit-position/scenario.json) | Compare implicit row and column numbers with explicit references. | 96 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-reductions](ms-csefit-reductions/scenario.json) | Compare the maximum, product and sample standard deviation of the same selected values. | 53 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-csefit-resize](ms-csefit-resize/scenario.json) | Make the result smaller and larger than the fixed output. Compare the written area with the spill reference. | 0 | 8 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-rowmajor](ms-csefit-rowmajor/scenario.json) | Repeat the hidden edit with row-major calculation of the same array. | 47 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-rows](ms-csefit-rows/scenario.json) | Use zero as the column or row index to select complete rows or columns. | 39 | 0 |
| [Microsoft / Range.CalculateRowMajorOrder](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) | [ms-csefit-scope](ms-csefit-scope/scenario.json) | Calculate a rectangle containing the array and both readers in row order and then normally. | 36 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-selector](ms-csefit-selector/scenario.json) | Use output coordinates to index a source one column narrower. | 60 | 0 |
| [Microsoft / Dynamic arrays and legacy CSE formulas](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-vs-legacy-cse-array-formulas) | [ms-csefit-shape](ms-csefit-shape/scenario.json) | Repeat a column in a wider target and compare a shorter target. Count and sum the results. | 65 | 0 |
| [Microsoft / Spilled range operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) | [ms-csefit-single](ms-csefit-single/scenario.json) | Use one output cell for the same expression and repeat the changes. | 0 | 0 |
| [Microsoft / Dynamic arrays and legacy CSE formulas](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-vs-legacy-cse-array-formulas) | [ms-csefit-sources](ms-csefit-sources/scenario.json) | Compare OFFSET, INDIRECT and CHOOSE under SUM as an input changes. | 36 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-sum](ms-csefit-sum/scenario.json) | Give SUM three INDEX selections in a three-cell legacy array. Change, clear and replace the middle input with an error. | 26 | 0 |
| [Microsoft / INDEX function](https://support.microsoft.com/en-us/excel/functions/index-function) | [ms-csefit-sumproduct](ms-csefit-sumproduct/scenario.json) | Use SUMPRODUCT on the same indexed values. Check both the fixed and dynamic outputs. | 0 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-switch](ms-csefit-switch/scenario.json) | Switch between row and column numbers without resizing the output. | 35 | 0 |
| [Microsoft / ROW function](https://support.microsoft.com/en-us/excel/functions/row-function) | [ms-csefit-textref](ms-csefit-textref/scenario.json) | Compare text and offset references derived from the output position. | 72 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-csefit-visible](ms-csefit-visible/scenario.json) | Compare fixed and dynamic subtotals over three INDEX selections. Hide, filter and reapply. | 36 | 0 |

### What reaches a formula when it selects a 3-D reference

[Microsoft's 3-D reference guide](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) describes the same address across worksheets and how moving tabs changes membership. [Exceljet](https://exceljet.net/formulas/combine-data-in-multiple-worksheets) shows how to combine data from several tabs with VSTACK. [Microsoft's CHOOSE examples](https://support.microsoft.com/en-us/excel/functions/choose-function) include returning ranges. We tested what happens when a reference to several tabs passes through a branch, a local variable or a workbook name. The [compiler's treatment of LAMBDA and LET](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/compile.rs#L1850-L1867) and [handling of names](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/compile.rs#L2541-L2599) suggested further comparisons. The outcomes below are our own Excel readings.

**Selecting sheets through a branch**

* In [select](ms-inorder-select/scenario.json), North!A1 is 1 and East!A1 is 2. Both engines open with zero for `=SUM(IF(North!B1,North:East!A1,0))`. At step 1 set North!B1 to 1. Excel returns 3 and DNA Calc returns `#REF!`. After changing East!A1 to 5, Excel returns 6 and DNA Calc still gives `#REF!`. Switching off restores agreement. [SUM without IF](ms-inorder-direct/scenario.json) and [IF with an ordinary two-cell range](ms-inorder-single/scenario.json) agree.
* [Branches](ms-inorder-branches/scenario.json) separates the true and false arguments. With the span in the false argument, the sum on open is 3 in Excel and `#VALUE!` in DNA Calc. Selecting it through CHOOSE at step 1 gives the same split. When the true argument is selected, Excel's SHEETS returns 2 even though ISREF returns FALSE. COUNT returns 2 in Excel and 0 in DNA Calc.
* [Error handling](ms-inorder-recover/scenario.json) shows the same 3 versus `#VALUE!` at step 1 for the fallback in IFERROR and IFNA. Put the span first instead and both engines give 17 for IFERROR and `#REF!` for IFNA. [IFS](ms-inorder-tests/scenario.json) differs even when the test is false. Excel takes the default 0 on open and DNA Calc gives `#VALUE!`. When true both give `#VALUE!`. SWITCH agrees in both states.
* [Consumers](ms-inorder-consumers/scenario.json) shows why the caller matters. At step 1 the selected result alone gives Excel `#VALUE!`, inside SUM it gives 3 and adding zero gives `#VALUE!`. DNA Calc returns `#REF!` for all three. The [driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L215-L222) writes Formula for `type` and Formula2 for `formula`. At step 2 Excel shows a leading `@` and returns `#REF!` for the standalone result. DNA Calc shows no `@`, so LEN of the formula text is 30 in Excel and 29 in DNA Calc. Writing Formula2 restores its original error.

**Which expression supplies the cells**

* [LET](ms-inorder-let/scenario.json) binding the span to t gives 3 in Excel and `#REF!` in DNA Calc whether SUM runs inside LET or outside it. Using the span as the final LET expression instead gives 3 and `#VALUE!`. Both can sum the span directly in the body.
* In [LAMBDA](ms-inorder-lambda/scenario.json) passing the span to a parameter for SUM gives 3 and `#VALUE!` on open. Passing the workbook name for the same cells gives 3 and `#REF!`. Summing the literal reference in the body agrees. [Redefining Parts](ms-inorder-defined/scenario.json) to select the span using IF affects SUM, SHEETS and VSTACK at step 2. Restoring the plain definition brings all three back into agreement.

**Sheet order, spill size and calculation scope**

* [Orders](ms-inorder-orders/scenario.json) selects all four sheets at step 1. Moving East after West at step 2 changes Excel's CONCAT from 1248 to 1428 and its NPV from about 11.03135 to 11.18161 (binary64 `4026100d2619a219` to `40265cfc6a612eb3`). DNA Calc gives `#REF!` through IF. Without IF both engines follow the new order and the count stays at four. The [move step](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L247-L254) actually moves the tab in each direction.
* In [manual mode](ms-inorder-manual/scenario.json) the input changes at step 2. Calculating A1 at step 3 spills four numbers in Excel and gives `#REF!` in DNA Calc. Only at step 4 do the readers update. Excel reports four rows and sum 15. After the move, calculating Grid at step 6 gives `1/4/2/8` in Excel. Turning off the branch and calculating restores agreement. In [shrink](ms-inorder-shrink/scenario.json) the selected list differs at step 1. Deleting East at step 2 reduces it to North alone and restores agreement even with the branch still selected.
* [Compact](ms-inorder-compact/scenario.json) opens with a blank sheet and an error between the two endpoints. TOCOL with ignore mode 3 through LET yields 1, 2 and 7 in Excel and `#REF!` in DNA Calc. A direct TOCOL agrees as both interior sheets receive values and trade places. Replacing the LET formula with the direct call restores agreement.

**When an endpoint needs quotes**

* [Opened](ms-inorder-opened/scenario.json) starts with Parts defined as `='One End:East'!$A$1`. Both sum the literal span to 3. Through Parts, Excel gives 3 for SUM, 2 for SHEETS and two rows for VSTACK. DNA Calc gives `#REF!` for each. Renaming One End to North at step 2 restores agreement. Restoring the space brings the errors back.
* [Apostrophe](ms-inorder-apostrophe/scenario.json) reproduces the failure at step 1 on the last tab. A [simple rename](ms-inorder-simple/scenario.json) agrees. In [interior](ms-inorder-interior/scenario.json) the name and its alias work when an interior tab gets a space. Renaming an endpoint at step 3 changes the named sums to 24 and `#REF!`. In [manualquote](ms-inorder-manualquote/scenario.json) the first difference appears when calculating just A1 at step 3.
* [Rewrite](ms-inorder-rewrite/scenario.json) isolates the address spelling. At step 1 SUM through Parts gives 3 and `#REF!`. At step 2 keep the quoted tabs and use `$A$1:$A$1` for the same cell. The sum, sheet count and spill agree. Switching back to `$A$1` at step 4 gives 11 and `#REF!`. Steps 5 and 6 repeat the switch. The [explicit range control](ms-inorder-double/scenario.json) agrees throughout.

**An extra pair of parentheses changes what North means**

* [Extra](ms-inorder-extra/scenario.json) opens with `=SUM((North:East!A1))` in the Excel Formula2 reading. The saved worksheet XML contains `SUM((North:'East'!A1))`. DNA Calc initially keeps those quotes. Both values are `#NAME?`. Writing the Excel spelling back via Formula2 at step 1 leaves Excel at `#NAME?` and changes DNA Calc to `#REF!`. At step 3, with the last tab renamed Far Side, FORMULATEXT shows `North:'Far Side'!A1` in Excel and `'North:Far Side'!A1` in DNA Calc. Removing the extra parentheses restores agreement. [Normal](ms-inorder-normal/scenario.json) uses standard syntax throughout.
* [Entered](ms-inorder-entered/scenario.json) defines the workbook name North as East!A2 at step 2, after re-entry. Excel sums East!A1:A2 to 22 and then 10 when A2 changes. DNA Calc stays at `#REF!`. The ordinary span still sums to 3. [Saved](ms-inorder-saved/scenario.json) defines North before re-entry. Both compute 22 and then 10 until the formula is re-entered at step 3.
* [Different sheets](ms-inorder-different/scenario.json) first points the name at North!A2. At step 2 Excel gives `#VALUE!` and DNA Calc gives `#REF!`. Point the name back to East!A2 and Excel gets 22. In [retitle](ms-inorder-retitle/scenario.json) changing the first tab name leaves the token North in Excel's grouped expression while the ordinary span follows the rename. After re-entry, at step 5, DNA Calc changes North to First in both expressions. In [namegroup](ms-inorder-namegroup/scenario.json) adding parentheses to the definition of Parts itself at step 1 gives `#NAME?` and `#REF!`. Restoring the ungrouped definition restores agreement.


```powershell
cargo xtask scenario --case ms-inorder-apostrophe --case ms-inorder-branches --case ms-inorder-compact --case ms-inorder-consumers --case ms-inorder-defined --case ms-inorder-different --case ms-inorder-direct --case ms-inorder-double --case ms-inorder-entered --case ms-inorder-extra --case ms-inorder-interior --case ms-inorder-lambda --case ms-inorder-let --case ms-inorder-manual --case ms-inorder-manualquote --case ms-inorder-namegroup --case ms-inorder-normal --case ms-inorder-opened --case ms-inorder-orders --case ms-inorder-recover --case ms-inorder-retitle --case ms-inorder-rewrite --case ms-inorder-saved --case ms-inorder-select --case ms-inorder-shrink --case ms-inorder-simple --case ms-inorder-single --case ms-inorder-tests --out target/three-d-branches
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 28 workbooks and 207 states. Of 868 formula readings, 654 matched and 214 differed. A fresh Excel session reproduced all 207 states in 28 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-apostrophe](ms-inorder-apostrophe/scenario.json) | Give the last endpoint an apostrophe. Change its value and restore the tab name. | 16 | 0 |
| [Microsoft / IF function](https://support.microsoft.com/en-us/excel/functions/if-function) | [ms-inorder-branches](ms-inorder-branches/scenario.json) | Select the same cells in opposite branches and by index. Count the selected sheets. | 13 | 0 |
| [Microsoft / TOCOL function](https://support.microsoft.com/en-us/excel/functions/tocol-function) | [ms-inorder-compact](ms-inorder-compact/scenario.json) | Flatten a rectangle through a LET variable. Ignore blank and error cells on interior sheets. | 12 | 0 |
| [Microsoft / IF function](https://support.microsoft.com/en-us/excel/functions/if-function) | [ms-inorder-consumers](ms-inorder-consumers/scenario.json) | Use the selected span directly, in arithmetic and through SUM. Change how the formula is entered. | 10 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-defined](ms-inorder-defined/scenario.json) | Redefine the workbook name as an IF result. Change the inputs and restore the direct reference. | 12 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-different](ms-inorder-different/scenario.json) | Point North at the other sheet before re-entry and then point it back to East. | 6 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-direct](ms-inorder-direct/scenario.json) | Sum the same span without IF and repeat the edits. | 0 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-double](ms-inorder-double/scenario.json) | Keep the explicit one-cell range throughout the endpoint rename. | 0 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-entered](ms-inorder-entered/scenario.json) | Re-enter the grouped expression before defining North as a cell on East. Change the named cell and delete the name. | 8 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-extra](ms-inorder-extra/scenario.json) | Re-enter the same sum with an extra pair of parentheses and rename the last tab. | 5 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-interior](ms-inorder-interior/scenario.json) | Rename an interior tab and then the first tab. Compare a name and its alias through an interior move. | 6 | 0 |
| [Microsoft / LAMBDA function](https://support.microsoft.com/en-us/excel/functions/lambda-function) | [ms-inorder-lambda](ms-inorder-lambda/scenario.json) | Pass the span to a LAMBDA, refer to it directly inside the body and pass the same cells via a name. | 12 | 0 |
| [Microsoft / LET function](https://support.microsoft.com/en-us/excel/functions/let-function) | [ms-inorder-let](ms-inorder-let/scenario.json) | Move SUM inside and outside LET and compare a direct span with a local variable. | 12 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-inorder-manual](ms-inorder-manual/scenario.json) | Calculate a selected four-sheet list, then its readers. Move an interior sheet before sheet calculation. | 17 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-manualquote](ms-inorder-manualquote/scenario.json) | Rename the first endpoint in manual mode. Calculate one cell, then the entire sheet. | 9 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-namegroup](ms-inorder-namegroup/scenario.json) | After opening, enclose the span in parentheses in the name definition. Restore the definition. | 20 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-normal](ms-inorder-normal/scenario.json) | Repeat the entry and tab changes with standard SUM syntax. | 0 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-opened](ms-inorder-opened/scenario.json) | Open a named span with a space in its first tab name. Remove and restore the space by renaming the tab. | 15 | 0 |
| [Microsoft / NPV function](https://support.microsoft.com/en-us/excel/functions/npv-function) | [ms-inorder-orders](ms-inorder-orders/scenario.json) | Swap two interior tabs. Read the order and discounted value with and without IF. | 8 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-inorder-recover](ms-inorder-recover/scenario.json) | Pass a span as the fallback for an error or as the expression being checked. | 4 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-retitle](ms-inorder-retitle/scenario.json) | Rename the first tab before and after re-entry. Compare the grouped formula with the ordinary span. | 7 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-rewrite](ms-inorder-rewrite/scenario.json) | Rewrite a quoted single address as an explicit range with identical start and end cells. Toggle between the two definitions. | 9 | 0 |
| [Microsoft / 3-D references](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) | [ms-inorder-saved](ms-inorder-saved/scenario.json) | Define North first. Edit the named cell and re-enter the same formula. | 5 | 0 |
| [Microsoft / IF function](https://support.microsoft.com/en-us/excel/functions/if-function) | [ms-inorder-select](ms-inorder-select/scenario.json) | Select the two-sheet reference, change its last value and switch back. | 2 | 0 |
| [Microsoft / IF function](https://support.microsoft.com/en-us/excel/functions/if-function) | [ms-inorder-shrink](ms-inorder-shrink/scenario.json) | Remove one endpoint of a selected two-sheet list and change the remaining input. | 2 | 0 |
| [Microsoft / SHEETS function](https://support.microsoft.com/en-us/excel/functions/sheets-function) | [ms-inorder-simple](ms-inorder-simple/scenario.json) | Change the first tab name to another simple word. Edit the same cell and restore the name. | 0 | 0 |
| [Microsoft / IF function](https://support.microsoft.com/en-us/excel/functions/if-function) | [ms-inorder-single](ms-inorder-single/scenario.json) | Select an ordinary two-cell range through IF. | 0 | 0 |
| [Microsoft / IFS function](https://support.microsoft.com/en-us/excel/functions/ifs-function) | [ms-inorder-tests](ms-inorder-tests/scenario.json) | Compare an unused IFS result with the default in SWITCH. Turn the first test on and off. | 4 | 0 |

### When a temperature prefix changes the spill size

Microsoft lists the temperature units and prefixes for [CONVERT](https://support.microsoft.com/en-us/excel/functions/convert-function) and describes [Excel's numerical limits](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result). The [conversion code](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-func/src/ported/misc_conversion_family.rs#L663-L697) handles kelvin prefixes differently according to the other scale. We tested whether an intermediate value can cross a limit even when the input and the number returned by DNA Calc are both finite. The results and thresholds below are observations from our workbooks. Hexadecimal values give the exact binary64 bits.

**Overflow when converting from kilokelvin**

* [Rankine](ms-unitpath-rank/scenario.json) opens with `A1=2^1015`. For `=CONVERT(A1,"kK","Rank")` Excel gives `#NUM!` and DNA Calc gives `7f6ccccccccccccd`. Halving the amount restores agreement. Restoring it brings the difference back through full calculation and rebuild. Removing the prefix in [plain kelvin](ms-unitpath-plain/scenario.json) gives agreement throughout.
* At step 1 of [adjacent inputs](ms-unitpath-up/scenario.json) the multiplier of `2^1014` is `3ff0624dd2f1a9fb` and both return the same number. Raising it one representable step to 1.024 at step 2 gives Excel `#NUM!` and DNA Calc `7f5d7dbf487fcb93`. Returning to the lower input at step 5 restores agreement.
* [Réaumur](ms-unitpath-reau/scenario.json) opens with the negative amount and the spelling `kkel`. Excel returns `#NUM!` for both the forward and return conversions. DNA Calc gives `ff5999999999999a` and recovers the input on the return trip. Removing the prefix, switching to Fahrenheit or using 100 restores agreement. With [Celsius, Fahrenheit or kelvin](ms-unitpath-scaled/scenario.json) as targets at the original positive amount, both engines give `#NUM!`. An incompatible target (metres) gives `#N/A` in both.

**Zero on the way to millikelvin**

* In [milli](ms-unitpath-milli/scenario.json), `=CONVERT(A1,"Rank","mK")` at `2^-1022` gives zero in Excel and `00a15c71c71c71c7` in DNA Calc on open. Doubling the input or converting to [unprefixed kelvin](ms-unitpath-kelvin/scenario.json) restores agreement.
* In [down](ms-unitpath-down/scenario.json) the difference remains at step 1 when the multiplier of `2^-1022` is `3ffccccccccccccc`. At step 2, one representable step higher (1.8), both return `2^-1022` scaled up by 1,000. Reversing the edit brings the difference back.
* [Formula entry](ms-unitpath-reenter/scenario.json) isolates the input. A subtraction entered after opening gives both engines `0004000000000000`, a nonzero value below the smallest normal double. At step 2 converting that cell from K to mK gives Excel zero and DNA Calc `008f400000000000`. Inlining the subtraction gives the same split at step 3. This avoids attributing a [difference on reopen](ms-reopen-least/scenario.json) to CONVERT.
* [Neighbor](ms-unitpath-neighbor/scenario.json) produces the smallest positive binary64 number at step 1. Converting K to yK gives zero and `01ca784379d99db5`. Adding a kilo prefix to the source makes the results agree. The same cell multiplied directly by `1E24`, passed through C to C or converted from g to yg agrees between engines.

**Which cells change and when**

* In manual mode for [overflow](ms-unitpath-upmanual/scenario.json) and [underflow](ms-unitpath-downmanual/scenario.json), calculating D1 at step 3 leaves the old conversion in E1. Calculating E1 at step 4 reveals the disagreement. Only after calculating F1:H3 at step 5 does Excel's sequence grow to three rows with sum 6 while DNA Calc keeps one row with sum 1. Removing the prefix and recalculating restores agreement at step 8.
* [Three conversions in one spill](ms-unitpath-array/scenario.json) open with identical D1 values and three rows on both sides. Excel has one error in D2 and one zero in D3. DNA Calc returns two nonzero numbers. F1 and F2 therefore count one each in Excel and zero each in DNA Calc. Removing both prefixes restores agreement at step 2. Restoring them in reverse order brings back each difference separately.


```powershell
cargo xtask scenario --case ms-unitpath-array --case ms-unitpath-down --case ms-unitpath-downmanual --case ms-unitpath-kelvin --case ms-unitpath-milli --case ms-unitpath-neighbor --case ms-unitpath-plain --case ms-unitpath-rank --case ms-unitpath-reau --case ms-unitpath-reenter --case ms-unitpath-scaled --case ms-unitpath-up --case ms-unitpath-upmanual --out target/temperature-prefix
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 13 workbooks and 113 states. Of 465 formula readings, 351 matched and 114 differed. A fresh Excel session reproduced all 113 states in 13 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-array](ms-unitpath-array/scenario.json) | Keep a matching first row while two conversions change in the spill below it. Count errors and zeros. | 12 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-down](ms-unitpath-down/scenario.json) | Move one representable step either side of 1.8 times the smallest normal number and sum the dependent sequence. | 12 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-downmanual](ms-unitpath-downmanual/scenario.json) | Calculate the Rankine amount, conversion and dependent sequence separately. Remove the milli prefix and restore it. | 17 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-kelvin](ms-unitpath-kelvin/scenario.json) | Remove the milli prefix with the same tiny Rankine input. | 0 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-milli](ms-unitpath-milli/scenario.json) | Convert Rankine to millikelvin. Double the amount and then restore it. | 5 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-neighbor](ms-unitpath-neighbor/scenario.json) | Vary the prefix and measure the smallest difference in kelvin. | 3 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-plain](ms-unitpath-plain/scenario.json) | Remove the kilo prefix and repeat the same changes. | 0 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-rank](ms-unitpath-rank/scenario.json) | Convert kilokelvin to Rankine. Halve the amount, restore it and recalculate. | 5 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-reau](ms-unitpath-reau/scenario.json) | Convert a negative amount to Réaumur. Change the prefix, target and sign. | 8 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-reenter](ms-unitpath-reenter/scenario.json) | Enter a subtraction that produces a subnormal number after opening. Compare inline and referenced conversion to millikelvin. | 11 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-scaled](ms-unitpath-scaled/scenario.json) | Convert kilokelvin to Celsius and Fahrenheit. Check invalid units at the same amount. | 0 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-up](ms-unitpath-up/scenario.json) | Increase the multiplier of 2^1014 through adjacent binary64 values around 1.024. Count the resulting spill. | 24 | 0 |
| [Microsoft / CONVERT function](https://support.microsoft.com/en-us/excel/functions/convert-function) | [ms-unitpath-upmanual](ms-unitpath-upmanual/scenario.json) | Calculate the amount, conversion to Rankine and spill separately. Remove the kilo prefix and restore it. | 17 | 0 |

### How spill references change after reopening and formula entry

Microsoft documents [TYPE's result codes](https://support.microsoft.com/en-us/excel/functions/type-function), [the # operator](https://support.microsoft.com/en-us/excel/spilled-range-operator) and [translation between Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2). [Exceljet's examples](https://exceljet.net/functions/type-function) show TYPE returning 64 for a range. [DNA Calc's formula readback](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/crates/calc-fml/src/eval/legacy.rs#L384-L415) treats a spill reference as a range. We tested when the two forms behave alike. In the [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/727c33869171a7d238b0bc2cc313a6e38e618a57/tools/excel-session/scenario-job.ps1#L215-L222), `type` writes Range.Formula and `formula` writes Range.Formula2. The Excel driver reads back Formula2. The results below come from our own workbooks.

**A spill can turn into one value**

* In [saved](ms-typehash-saved/scenario.json), B2 spills 1, 2 and 3. H3 holds `=TYPE(B2#)`. On opening, Excel reports 64 (`4050000000000000`) and DNA Calc reports 1 (`3ff0000000000000`) with `=TYPE(@B2#)`. The saved H3 expression contains ANCHORARRAY and no SINGLE. Ordinary calculation retains the split. Formula2 at step 2 restores agreement and Formula at step 3 brings the split back. With one source cell the numbers match but FORMULATEXT still differs.
* [Position](ms-typehash-positions/scenario.json) changes DNA Calc's result to 16 outside the source rows, 2 for intersecting text and 4 for a logical value. Excel gives 64 throughout these multi-cell examples. The [rectangle](ms-typehash-rectangle/scenario.json), [explicit intersection](ms-typehash-explicit/scenario.json) and [SUMPRODUCT](ms-typehash-protect/scenario.json) controls agree.
* [Copy](ms-typehash-copy/scenario.json) the absolute reference to H6 and the results there are 64 and 16. Fill H2:H6 at step 2 and the sums are 320 and 35. Writing H2 with Formula2 fixes just that row. Filling again restores the whole column.
* In [blocked](ms-typehash-blocked/scenario.json) the text differs from step 1. Both return 16 while B4 obstructs the spill. Clearing B4 at step 3 produces three rows in L and a sum of 6 in Excel, one row and a sum of 1 in DNA Calc. Writing with Formula2 before clearing B4 restores agreement. In [manual mode](ms-typehash-manual/scenario.json) entering H3 with Formula changes its result at step 3 in DNA Calc. The dependent sums diverge only after calculating J1:M4 at step 4.
* [SEQUENCE inside TYPE](ms-typehash-generated/scenario.json) opens with 64 in both. DNA Calc adds a leading `@`, changing the length of the formula from 19 to 20. In [indirect](ms-typehash-indirect/scenario.json) at step 1 Excel shows `=TYPE(@INDIRECT("B2#"))` and DNA Calc shows `=@TYPE(INDIRECT("B2#"))`. TYPE agrees here too. FORMULATEXT exposes the difference.

**Where the intersection happens**

* [Multiply](ms-typehash-multiply/scenario.json) two one-cell spills with `=SUM(B2#*D2#)` through Formula. At step 2 both return 2, but DNA Calc inserts `@` before each reference. Growing to three rows gives 28 in Excel and 8 in DNA Calc. [SUMPRODUCT](ms-typehash-multiplycontrol/scenario.json) agrees. The same growth at step 3 gives 5 and 6 for [a conditional sum](ms-typehash-condition/scenario.json). The [transposed sum](ms-typehash-transpose/scenario.json) already differs on open, 6 and 2.
* In [fallback](ms-typehash-fallback/scenario.json) step 2, Excel shows `=@IFERROR(B2#,99)` and DNA Calc shows `=IFERROR(@B2#,99)`. After growth, H3 gets the first value in Excel (1) and the value in its own row in DNA Calc (2).
* With [a LAMBDA parameter](ms-typehash-lambda/scenario.json), Excel shows `=@LAMBDA(x,TYPE(@x))(B2#)` after Formula entry at step 2. DNA Calc shows `=LAMBDA(x,TYPE(x))(B2#)`. After growth Excel gives 1 and DNA Calc gives 64. For [SUM(x+1)](ms-typehash-parameter/scenario.json) at step 2 the results are 3 and 9. [LET with TYPE](ms-typehash-binding/scenario.json) agrees.
* **One refusal.** In [LET arithmetic](ms-typehash-let-ref/scenario.json) both show `=LET(x,B2#,SUM(@x+1))`. On growth at step 2 Excel returns 3 and DNA Calc refuses evaluation with `AreaAsValue`. Shrinking restores agreement. After Formula2 entry the spill can grow again. [LET with a plain sum](ms-typehash-let-sum/scenario.json) agrees throughout.

**Identical formula text can hide a numerical difference**

* Enter `=SUM(TAKE(B2:B4,3)+1)` in H3 through Formula in [take](ms-typehash-take/scenario.json). Both show the same formula at step 1. Excel returns 9 and DNA Calc returns 3. In H7 at step 2 Excel still gives 9 and DNA Calc gives `#VALUE!`. [DROP](ms-typehash-drop/scenario.json) gives 7 in Excel and the same two DNA Calc results. Changing B4 affects only Excel's sum. Changing B3 affects both. Formula2 entry in each row restores agreement. [Computing the input array](ms-typehash-take-array/scenario.json) and [taking one row](ms-typehash-take-one/scenario.json) also give matching results.

**How INDIRECT resolves a name**

* In [named](ms-typehash-named/scenario.json), SourceCells refers to `=Grid!$B$2#`. On open, both sum the name directly to 6. Through `INDIRECT("SourceCells")`, Excel gives 6, TRUE and 3 for SUM, ISREF and ROWS. DNA Calc gives `#REF!`, FALSE and `#REF!`. Both can use `INDIRECT("B2#")` or `INDIRECT("AnchorCell#")` where AnchorCell names B2.
* [Redefine](ms-typehash-rebind/scenario.json) the name from B2:B4 to B2# at steps 1 and 5. The sum through INDIRECT changes from 6 to `#REF!` only in DNA Calc. Restoring the literal area restores agreement. With [parentheses](ms-typehash-parentheses/scenario.json) around the spill in the name definition, both give `#REF!` through INDIRECT and still sum the name directly to 6 on open.


```powershell
cargo xtask scenario --case ms-typehash-binding --case ms-typehash-blocked --case ms-typehash-condition --case ms-typehash-copy --case ms-typehash-drop --case ms-typehash-explicit --case ms-typehash-fallback --case ms-typehash-generated --case ms-typehash-indirect --case ms-typehash-lambda --case ms-typehash-let-ref --case ms-typehash-let-sum --case ms-typehash-manual --case ms-typehash-multiply --case ms-typehash-multiplycontrol --case ms-typehash-named --case ms-typehash-parameter --case ms-typehash-parentheses --case ms-typehash-positions --case ms-typehash-protect --case ms-typehash-rebind --case ms-typehash-rectangle --case ms-typehash-saved --case ms-typehash-take --case ms-typehash-take-array --case ms-typehash-take-one --case ms-typehash-transpose --out target/spill-intersection
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `727c33869171` were compared across 27 workbooks and 253 states. Of 1,268 formula readings, 1,020 matched and 247 differed. DNA Calc refused 1 readings. A fresh Excel session reproduced all 253 states in 27 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / LET function](https://support.microsoft.com/en-us/excel/functions/let-function) | [ms-typehash-binding](ms-typehash-binding/scenario.json) | Bind the spill locally with LET and pass it to TYPE. | 0 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-blocked](ms-typehash-blocked/scenario.json) | Enter TYPE while the spill has one cell. Grow into a blocker, clear it and repeat after Formula2 entry. | 10 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-condition](ms-typehash-condition/scenario.json) | Test a condition on the spill that also supplies the values to sum. | 8 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-copy](ms-typehash-copy/scenario.json) | Copy an absolute spill reference below the source, fill the intervening rows and repeat after Formula2 entry. | 27 | 0 |
| [Microsoft / DROP function](https://support.microsoft.com/en-us/excel/functions/drop-function) | [ms-typehash-drop](ms-typehash-drop/scenario.json) | Drop the first row. Change the excluded and included cells separately. | 10 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-explicit](ms-typehash-explicit/scenario.json) | Explicitly intersect the spill inside TYPE. | 0 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-fallback](ms-typehash-fallback/scenario.json) | Place IFERROR beside the second output row and compare which element reaches it. | 8 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-generated](ms-typehash-generated/scenario.json) | Generate the array inside TYPE and compare both engines’ formula text and its length. | 14 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-indirect](ms-typehash-indirect/scenario.json) | Read the same spill through INDIRECT. Check both the result and the placement of @. | 3 | 0 |
| [Microsoft / LAMBDA function](https://support.microsoft.com/en-us/excel/functions/lambda-function) | [ms-typehash-lambda](ms-typehash-lambda/scenario.json) | Pass the spill into a LAMBDA that calls TYPE. Compare where the intersection occurs. | 8 | 0 |
| [Microsoft / LET function](https://support.microsoft.com/en-us/excel/functions/let-function) | [ms-typehash-let-ref](ms-typehash-let-ref/scenario.json) | Grow a single-cell spill inside LET and check whether the arithmetic can still be evaluated. | 0 | 1 |
| [Microsoft / LET function](https://support.microsoft.com/en-us/excel/functions/let-function) | [ms-typehash-let-sum](ms-typehash-let-sum/scenario.json) | Remove the addition inside LET and compare the same changes in spill size. | 0 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-manual](ms-typehash-manual/scenario.json) | Re-enter TYPE in manual mode and calculate the dependent sequence and sum separately. Switch entry method to recover. | 27 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-multiply](ms-typehash-multiply/scenario.json) | Enter a sum of products while each input has one cell, then expand both inputs. | 8 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-multiplycontrol](ms-typehash-multiplycontrol/scenario.json) | Repeat the product using SUMPRODUCT with the same two spills. | 0 | 0 |
| [Microsoft / INDIRECT function](https://support.microsoft.com/en-us/excel/functions/indirect-function) | [ms-typehash-named](ms-typehash-named/scenario.json) | Name a spill directly and read it through INDIRECT with and without a sheet qualifier. Change its size and block its output. | 50 | 0 |
| [Microsoft / LAMBDA function](https://support.microsoft.com/en-us/excel/functions/lambda-function) | [ms-typehash-parameter](ms-typehash-parameter/scenario.json) | Read a spill through a LAMBDA parameter, then replace Formula entry with Formula2. | 4 | 0 |
| [Microsoft / INDIRECT function](https://support.microsoft.com/en-us/excel/functions/indirect-function) | [ms-typehash-parentheses](ms-typehash-parentheses/scenario.json) | Enclose the same named spill in parentheses and repeat those edits. | 0 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-positions](ms-typehash-positions/scenario.json) | Place TYPE beside and below a vertical spill, then change numbers to text, logical values, a row and a matrix. | 27 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-protect](ms-typehash-protect/scenario.json) | Give TYPE an array context inside SUMPRODUCT. | 0 | 0 |
| [Microsoft / INDIRECT function](https://support.microsoft.com/en-us/excel/functions/indirect-function) | [ms-typehash-rebind](ms-typehash-rebind/scenario.json) | Replace a literal range in the name definition with the same three cells reached through #. Restore the range and repeat. | 12 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-rectangle](ms-typehash-rectangle/scenario.json) | Use a literal rectangle with the same extent as the spill. | 0 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-typehash-saved](ms-typehash-saved/scenario.json) | Open a three-row spill with TYPE in the middle row. Compare re-entry through Formula2 and Formula. | 9 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-typehash-take](ms-typehash-take/scenario.json) | Read the first three cells with TAKE. Compare the same sum in and below their rows, then edit each input. | 10 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-typehash-take-array](ms-typehash-take-array/scenario.json) | Turn the source into a computed array inside TAKE before using identical arithmetic. | 0 | 0 |
| [Microsoft / TAKE function](https://support.microsoft.com/en-us/excel/functions/take-function) | [ms-typehash-take-one](ms-typehash-take-one/scenario.json) | Restrict TAKE to one row and repeat the same edits. | 0 | 0 |
| [Microsoft / Formula vs Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-typehash-transpose](ms-typehash-transpose/scenario.json) | Transpose the spill inside SUM and compare opening and re-entry. | 12 | 0 |

### Which array errors survive a calculation and a save

Microsoft documents [empty and nested array errors](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error), [blocked spills](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) and [ERROR.TYPE](https://support.microsoft.com/en-us/excel/functions/error-type-function). [EngineerExcel's circuit example](https://engineerexcel.com/complex-number-functions-in-excel/) uses COMPLEX and IMDIV to calculate current. Our own tests of complex arithmetic, suffixes and precision led to a difference when the inputs come from a dynamic array. [DNA Calc's complex operand reader](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/catalogue/engineering.rs#L222-L296) and [ToolPak argument list](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-catalogue/src/arguments.rs#L5-L36) suggested testing other functions and argument positions. The observations below come from these workbooks.

**A different error can block a second spill**

* In [zero](ms-phasor-zero/scenario.json), set A1 from 2 to 0. At step 1 `=IMSUM(SEQUENCE(A1))` gives `#VALUE!` in Excel and `#CALC!` in DNA Calc. Ordinary calculation, full calculation and rebuild preserve the split. Restoring one row clears it. [SUM](ms-phasor-sum/scenario.json) agrees throughout.
* In [filter](ms-phasor-filter/scenario.json), removing the last match leaves FILTER at `#CALC!` in both engines. IMSUM and IMPRODUCT return `#VALUE!` versus `#CALC!`. ERROR.TYPE returns 3 versus 14. A sequence of that many rows fits above H5 only in Excel. Clearing H5 exposes the longer output. [Supplying zero for no matches](ms-phasor-default/scenario.json) keeps the results aligned.
* [Blocking the source](ms-phasor-obstruct/scenario.json) instead gives `#VALUE!` versus `#SPILL!`, so the second sequence has 3 versus 9 rows. [Argument order](ms-phasor-priority/scenario.json) matters when an earlier error competes with NA(). The [ordinary errors](ms-phasor-ordinary/scenario.json) agree. In manual mode, the first divergence occurs at step 3 when [calculating everything together](ms-phasor-together/scenario.json), step 4 when [calculating the source first](ms-phasor-manual/scenario.json) and step 5 when [calculating just the readers](ms-phasor-readers/scenario.json) before ordinary calculation.

**The function and argument position matter**

* In [width](ms-phasor-width/scenario.json), the first zero-row edit gives `#CALC!` in B1. GCD, LCM, MULTINOMIAL, SERIESSUM and FVSCHEDULE agree when given B1 directly. With VSTACK(B1) or B1:B2 they give `#VALUE!` in Excel versus `#CALC!` in DNA Calc. The same split occurs with a blocked sequence at step 2, this time against `#SPILL!`. SUM agrees in all three columns.
* In [flows](ms-phasor-flows/scenario.json), XIRR differs on the single cell and XNPV on the two-cell range, for both amounts and dates. All four VSTACK calls agree on `#NUM!` with the unequal lengths. In [roles](ms-phasor-roles/scenario.json), the holiday argument of WORKDAY and NETWORKDAYS, including their INTL versions, and the guess for XIRR give `#VALUE!` versus the source error. The date, day count, weekend and XNPV rate inputs agree. Clearing the obstruction restores agreement at step 3.

**An unobstructed output loses its second row on open**

* In [saved](ms-phasor-saved/scenario.json), B2 blocks B1's sequence. C1 contains `=VSTACK(B1,2)` and has room for two rows. Excel's saved worksheet XML records C1:C2 and a 2 in C2. At state 0 both engines show `#SPILL!` in C1. Excel has no C2 value and DNA Calc has 2 (`4000000000000000`). Ordinary calculation restores C2 even though B1 remains blocked. In [unrelated](ms-phasor-unrelated/scenario.json), ROWS starts at 1 versus 2 and ISBLANK(C2) gives TRUE versus FALSE. Entering 2 in unrelated A6 restores agreement.
* [Returning B1:B2 directly](ms-phasor-plain/scenario.json) loses the 7 in the second row on open. A [two-by-two result](ms-phasor-matrix/scenario.json) loses the other three cells. Moving the error to the [second position](ms-phasor-tail/scenario.json), creating the [obstruction after opening](ms-phasor-live/scenario.json), or opening with [a calculation error](ms-phasor-calcfirst/scenario.json) all match.
* In [manual mode](ms-phasor-anchor/scenario.json), calculating B1 and the readers leaves the difference. Calculating C1 restores the second row at step 4 and calculating the readers restores their agreement at step 5. [Targeting C2](ms-phasor-child/scenario.json) leaves it blank in Excel until ordinary calculation at step 4.

Seventeen workbooks diverged and six controls matched throughout. The published cases had no refused operations or formula text differences. During exploration Excel rejected entry of `=1E308`. We excluded that capture and used multiplication to reach the same magnitude in a separate comparison.

```powershell
cargo xtask scenario --case ms-phasor-anchor --case ms-phasor-calcfirst --case ms-phasor-child --case ms-phasor-default --case ms-phasor-filter --case ms-phasor-flows --case ms-phasor-live --case ms-phasor-manual --case ms-phasor-matrix --case ms-phasor-nested --case ms-phasor-obstruct --case ms-phasor-ordinary --case ms-phasor-plain --case ms-phasor-priority --case ms-phasor-readers --case ms-phasor-roles --case ms-phasor-saved --case ms-phasor-sum --case ms-phasor-tail --case ms-phasor-together --case ms-phasor-unrelated --case ms-phasor-width --case ms-phasor-zero --out target/array-errors
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 23 workbooks and 211 states. Of 1,635 formula readings, 1,375 matched and 260 differed. A fresh Excel session reproduced all 211 states in 23 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-anchor](ms-phasor-anchor/scenario.json) | Calculate the blocked source, then the stack anchor between two reader calculations in manual mode. | 24 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-calcfirst](ms-phasor-calcfirst/scenario.json) | Save a different error in the first position, then create the obstruction by editing the size after opening. | 0 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-child](ms-phasor-child/scenario.json) | Calculate the absent second output and its readers in manual mode, then run ordinary calculation. | 20 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-default](ms-phasor-default/scenario.json) | Supply zero when the same filter has no matching row. | 0 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-filter](ms-phasor-filter/scenario.json) | Remove the last matching complex value. Check whether the result of ERROR.TYPE makes a second spill reach H5. | 27 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-phasor-flows](ms-phasor-flows/scenario.json) | Compare cash flows and dates supplied as scalars or arrays to XIRR and XNPV. | 12 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-live](ms-phasor-live/scenario.json) | Cause the identical obstruction after opening. Check the stack before and after the blocked source recovers. | 0 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-manual](ms-phasor-manual/scenario.json) | Calculate the source by itself and then recalculate the readers. | 24 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-matrix](ms-phasor-matrix/scenario.json) | Check both dimensions of a saved two-by-two output whose first element is the error. | 5 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-nested](ms-phasor-nested/scenario.json) | Ask MAP for one value and then a nested array. Compare source and aggregate errors. | 4 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-obstruct](ms-phasor-obstruct/scenario.json) | Grow the input into an occupied cell. Repeat the edit, clear the obstruction, shrink and block again. | 24 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-ordinary](ms-phasor-ordinary/scenario.json) | Replace the source with familiar worksheet errors and read them through the same functions. | 0 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-plain](ms-phasor-plain/scenario.json) | Return the source rectangle directly, including the occupied cell under the blocked formula. | 5 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-priority](ms-phasor-priority/scenario.json) | Reverse two arguments or two cells containing different errors. Repeat with a blocked output and a division error. | 12 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-readers](ms-phasor-readers/scenario.json) | Calculate only readers while the source is pending, then use ordinary calculation. | 18 | 0 |
| [Microsoft / WORKDAY function](https://support.microsoft.com/en-us/excel/functions/workday-function) | [ms-phasor-roles](ms-phasor-roles/scenario.json) | Move the error between a date, day count, weekend mask and holiday list. Also compare a financial guess and a rate. | 15 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-saved](ms-phasor-saved/scenario.json) | Reopen an unobstructed two-row stack starting with a blocked array error. Run ordinary calculation before changing anything. | 1 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-sum](ms-phasor-sum/scenario.json) | Use SUM on the same sequence as a control for the zero-row edit. | 0 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-tail](ms-phasor-tail/scenario.json) | Place the same error second in the stack and repeat the opening and edit sequence. | 0 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-together](ms-phasor-together/scenario.json) | Calculate the dirty source and both sets of dependents in a single range. | 30 | 0 |
| [How to correct a #SPILL! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-phasor-unrelated](ms-phasor-unrelated/scenario.json) | Edit an unrelated cell with the source still blocked. Check the second row and the downstream counts. | 5 | 0 |
| [Microsoft / SERIESSUM function](https://support.microsoft.com/en-us/excel/functions/seriessum-function) | [ms-phasor-width](ms-phasor-width/scenario.json) | Compare a scalar, a one-element array and a two-cell range in integer, series and schedule functions. | 30 | 0 |
| [How to correct a #CALC! error](https://support.microsoft.com/en-us/excel/how-to-correct-a-calc-error) | [ms-phasor-zero](ms-phasor-zero/scenario.json) | Request zero rows inside IMSUM and then restore one and two rows. | 4 | 0 |

### A cleared cell inside IFERROR can remove an entire histogram

Microsoft describes [FREQUENCY's overflow bucket](https://support.microsoft.com/en-us/excel/functions/frequency-function) and describes empty cells as empty text in [IFERROR](https://support.microsoft.com/en-us/excel/functions/iferror-function) and [IFNA](https://support.microsoft.com/en-us/excel/functions/ifna-function). A [histogram report](https://learn.microsoft.com/en-nz/answers/questions/5089045/data-analysis-histogram-tool-seems-to-be-treating) discusses rounding a calculated boundary. The repeated decimal additions and rounded bounds matched in our exploratory tests. We then varied what supplies a bin. [DNA Calc's argument handling](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/catalogue/statistics.rs#L632-L690) suggested checking an argument error against an error inside a range. The results below come from our workbooks.

**A single cleared input**

* In [one](ms-histedit-one/scenario.json), start with B1 equal to 1 and D1 equal to `=FREQUENCY({0;2},IFERROR(B1,0))`. Both engines spill two ones. Clear B1 at step 1. Excel returns `#VALUE!` and removes D2. DNA Calc retains both ones (each `3ff0000000000000`). Ordinary calculation, full calculation and rebuild preserve the split. Entering `=""` in B1 restores agreement at step 5. [Using B1 directly](ms-histedit-direct/scenario.json) matches throughout.
* With [the same expression as data](ms-histedit-data/scenario.json), Excel gives `#VALUE!` and DNA Calc spills two zeros. Both give a count of 1 and ISBLANK of TRUE for the inner expression. Putting it in a separate cell first gives both engines the same histogram. A blank [IFNA fallback](ms-histedit-fallback/scenario.json) first diverges at step 2 when C1 becomes `#N/A` and selects B1.
* [Re-entering the formula](ms-histedit-reenter/scenario.json) keeps the difference. Adding zero removes it. A one-cell area or TAKE of one row brings it back, while [two input cells](ms-histedit-two/scenario.json) agree even when both are cleared.

**Error order and calculation scope**

* In [priority](ms-histedit-priority/scenario.json) at step 1, Excel gives `#VALUE!` where DNA Calc returns the data cell's `#N/A`. Supplying NA() directly as the first argument gives `#N/A` in both. With the cleared expression first and division by zero second, Excel gives `#VALUE!` and DNA Calc gives `#DIV/0!`.
* With [D2 occupied](ms-histedit-blocked/scenario.json), Excel opens with `#VALUE!` and DNA Calc with `#SPILL!`. Removing the obstruction restores only DNA Calc's spill. Entering zero in B1 restores agreement. In [manual mode](ms-histedit-manual/scenario.json), calculating the readers first still matches. Calculating D1 at step 4 removes the spill in Excel. At step 5 the readers give one row and `#VALUE!` in Excel versus two rows and a sum of 3 in DNA Calc. Entering zero and calculating the whole range restores agreement at step 8.

**Other functions that receive the cleared value**

* At step 1 [VSTACK and HSTACK](ms-histedit-stack/scenario.json) give `#VALUE!` in Excel while DNA Calc spills 0 and 2 vertically or 2 and 0 horizontally. TYPE of the vertical expression gives 16 versus 64. Direct references and adding zero both match. [Seven selection or reshaping functions](ms-histedit-reshape/scenario.json) also give `#VALUE!` versus zero. SORT, UNIQUE, TRANSPOSE, EXPAND and WRAPROWS agree in that workbook.
* [LAMBDA readers](ms-histedit-lambda/scenario.json) ignore the element in their function bodies. After the clear, Excel gives `#VALUE!` for all five. DNA Calc returns 1 for MAP, BYROW and BYCOL and 6 for REDUCE and SCAN starting at 5. [Passing the result through C1](ms-histedit-lambda-cell/scenario.json) restores agreement.
* [Paired statistics](ms-histedit-paired/scenario.json) show a different error at step 1 for 20 of 21 formulas. For example, PROB and CORREL give `#VALUE!` in Excel versus `#DIV/0!` with one partner or `#N/A` with two. The direct reference control matches throughout.

Eleven workbooks diverged and seven controls matched throughout. These results describe related consequences of one cleared input. No formula text differences or refused operations occurred in the published cases. Excel rejected some RANK.EQ formulas during exploratory workbook creation. Those attempts are excluded.

```powershell
cargo xtask scenario --case ms-histedit-blocked --case ms-histedit-data --case ms-histedit-direct --case ms-histedit-fallback --case ms-histedit-lambda --case ms-histedit-lambda-cell --case ms-histedit-manual --case ms-histedit-one --case ms-histedit-paired --case ms-histedit-paired-direct --case ms-histedit-priority --case ms-histedit-reenter --case ms-histedit-reshape --case ms-histedit-reshape-pair --case ms-histedit-stack --case ms-histedit-stack-add --case ms-histedit-stack-direct --case ms-histedit-two --out target/histogram-blanks
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 18 workbooks and 169 states. Of 1,117 formula readings, 969 matched and 148 differed. A fresh Excel session reproduced all 169 states in 18 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-blocked](ms-histedit-blocked/scenario.json) | Open with the next output cell occupied. Clear the obstruction, then change the empty bin to zero and back. | 8 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-data](ms-histedit-data/scenario.json) | Clear the data cell inside IFERROR. Compare a direct reference, COUNT and a separately calculated copy of the same expression. | 4 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-direct](ms-histedit-direct/scenario.json) | Keep the reference to the bin direct through the same clear and replacement sequence. | 0 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-histedit-fallback](ms-histedit-fallback/scenario.json) | Select a blank fallback with IFNA, then replace it with empty text and a number. | 15 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-histedit-lambda](ms-histedit-lambda/scenario.json) | Ignore the array element inside each LAMBDA. Check whether the result counts one call or returns an error. | 10 | 0 |
| [Microsoft / IFERROR function](https://support.microsoft.com/en-us/excel/functions/iferror-function) | [ms-histedit-lambda-cell](ms-histedit-lambda-cell/scenario.json) | Put the same IFERROR result in a worksheet cell before passing it to the five LAMBDA functions. | 0 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-manual](ms-histedit-manual/scenario.json) | Calculate readers before and after the anchor in manual mode. Restore a zero and calculate them together. | 10 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-one](ms-histedit-one/scenario.json) | Clear a single bin inside IFERROR and then compare empty text, zero and a handled error. | 4 | 0 |
| [Microsoft / CORREL function](https://support.microsoft.com/en-us/excel/functions/correl-function) | [ms-histedit-paired](ms-histedit-paired/scenario.json) | Clear one value in paired statistics, with single and unequal input sizes. Compare the error chosen by each reader. | 40 | 0 |
| [Microsoft / CORREL function](https://support.microsoft.com/en-us/excel/functions/correl-function) | [ms-histedit-paired-direct](ms-histedit-paired-direct/scenario.json) | Use a plain cell reference with the same statistical readers and edits. | 0 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-priority](ms-histedit-priority/scenario.json) | Set an error in a data cell, supply the same error directly, then exchange the order of the blank and the error. | 6 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-reenter](ms-histedit-reenter/scenario.json) | Rewrite the bin expression after a clear. Alternate numeric coercion, a one-cell area, two cells and TAKE. | 12 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-histedit-reshape](ms-histedit-reshape/scenario.json) | Compare selection, reshaping and sorting functions when IFNA receives one cleared cell. | 21 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-histedit-reshape-pair](ms-histedit-reshape-pair/scenario.json) | Repeat the array operations with a two-cell input containing the same cleared cell. | 0 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-histedit-stack](ms-histedit-stack/scenario.json) | Stack a handled blank vertically and horizontally. Check the actual output, rows, sum and an outer error handler. | 18 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-histedit-stack-add](ms-histedit-stack-add/scenario.json) | Force arithmetic on the handled value before stacking it. | 0 | 0 |
| [Microsoft / VSTACK function](https://support.microsoft.com/en-us/excel/functions/vstack-function) | [ms-histedit-stack-direct](ms-histedit-stack-direct/scenario.json) | Pass the same cleared cell directly to both stack functions. | 0 | 0 |
| [Microsoft / FREQUENCY function](https://support.microsoft.com/en-us/excel/functions/frequency-function) | [ms-histedit-two](ms-histedit-two/scenario.json) | Give IFERROR a second input cell. Clear one bin and then both, then restore numeric bounds. | 0 | 0 |

### When a saved zero changes a spill after reopening

Microsoft describes [underflow and the lower limit for normal numbers](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) and [how Excel recalculates dependents and volatile functions](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation). DNA Calc's [save code](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-doc/src/save/mod.rs#L1308-L1313) explicitly caches subnormal results as zero. These experiments use Excel's own saved files. The following observations concern which values each engine exposes on opening and recalculating them.

* **Two identical formulas can disagree.** In [fresh](ms-reopen-fresh/scenario.json), B1 computes `=1.5*2^-1022-2^-1022`. The worksheet XML stores zero for B1 and 0.5 for C1 (`=B1*2^1022`). At state 0 Excel reads positive zero in B1 and DNA Calc gives 2^-1023 (`0008000000000000`). Ordinary calculation leaves that difference in place. Entering the same reader in C2 gives Excel 0 beside 0.5 at state 2. DNA Calc gives 0.5 in both. Calculating C1, B1 and then both readers separately restores agreement at state 6.
* **Changing which cell depends on the edit reverses the effect.** In [same-edit](ms-reopen-same-edit/scenario.json), writing zero over zero in A2 changes C2 alone among the two scaled readers. At state 1 Excel's sequence shrinks from three rows to one and its sum drops from 6 to 1. DNA Calc keeps three rows and 6. Repeating the exponent in A1 restores agreement. With A2 also in B1's [IF condition](ms-reopen-source-edit/scenario.json), the very first edit restores agreement. With [INDIRECT in C1](ms-reopen-volatile-reader/scenario.json), the saved 0.5 is already zero in Excel at state 0 while C2 still reads 0.5. Making the source volatile instead restores the tiny value on open for both scalar and array formulas.
* **Calculation scope matters.** The middle element B2 of [this spill](ms-reopen-child/scenario.json) opens as zero in Excel and 2^-1023 in DNA Calc. After calculating only C1:F3 in manual mode, Excel counts two zeros and returns a one-row sequence. DNA Calc counts one zero and returns three rows. Targeting B2 then the readers leaves this split until ordinary calculation at state 5. Targeting [the anchor](ms-reopen-anchor/scenario.json) restores B2 at state 3 and the readers catch up at state 4. [Calculating both together](ms-reopen-together/scenario.json) restores agreement at state 3.
* **The arithmetic path matters.** Adjacent operands give opening zeros in Excel versus `0000000000000001` and `8000000000000001` in DNA Calc. After refreshing source and readers, both engines scale these to ±2^-52 and give SIGN results of 0 and -1 respectively. EXP(-709) also opens as zero versus `0008bfe55de02338`. Division by two gives zero throughout in both engines. The smallest normal result and crossing the boundary by a live edit also match throughout.

Ten workbooks diverged and five controls matched. These are related observations of the saved values and their dependents. All agreed after full calculation and rebuild. No refused operations or formula text differences were observed.

```powershell
cargo xtask scenario --case ms-reopen-anchor --case ms-reopen-child --case ms-reopen-exponential --case ms-reopen-fresh --case ms-reopen-half-division --case ms-reopen-least --case ms-reopen-least-negative --case ms-reopen-live --case ms-reopen-normal --case ms-reopen-same-edit --case ms-reopen-source-edit --case ms-reopen-together --case ms-reopen-volatile-array --case ms-reopen-volatile-reader --case ms-reopen-volatile-source --out target/reopening-numbers
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 15 workbooks and 141 states. Of 794 formula readings, 656 matched and 138 differed. A fresh Excel session reproduced all 141 states in 15 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-anchor](ms-reopen-anchor/scenario.json) | Target the spill anchor between two reader calculations. Track the child, INDEX, COUNTIF and downstream sequence. | 15 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-child](ms-reopen-child/scenario.json) | Recalculate the readers and then only a spill child containing the saved zero. Check when the downstream sequence regrows. | 23 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-exponential](ms-reopen-exponential/scenario.json) | Compare a tiny EXP result with its saved readers and a fresh calculation, independently of cell precedents. | 10 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-fresh](ms-reopen-fresh/scenario.json) | Compare saved and newly entered readers of half the smallest normal number, then recalculate the source and readers separately. | 11 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-half-division](ms-reopen-half-division/scenario.json) | Reach half the smallest normal by division and test whether calculating the source recovers a nonzero result. | 0 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-least](ms-reopen-least/scenario.json) | Subtract adjacent normal doubles and read the least positive result through SIGN, equality and scaling. | 8 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-least-negative](ms-reopen-least-negative/scenario.json) | Reverse the adjacent operands to obtain the least negative magnitude and check its saved sign. | 10 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-live](ms-reopen-live/scenario.json) | Start at a normal difference and enter the subnormal range by editing the exponent after opening. | 0 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-normal](ms-reopen-normal/scenario.json) | Keep the difference exactly at the smallest normal double as a control for the reader sequence. | 0 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-same-edit](ms-reopen-same-edit/scenario.json) | Rewrite the input of just one reader with the same zero and check which scaled values and spill dimensions change. | 23 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-source-edit](ms-reopen-source-edit/scenario.json) | Put the same zero in the source condition as well, then repeat the reader edit and switch branches. | 1 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-together](ms-reopen-together/scenario.json) | Include both spills and their readers in the same range calculation after reading the saved zero. | 9 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-volatile-array](ms-reopen-volatile-array/scenario.json) | Make the array source volatile and check whether its middle element recovers before any reader edit. | 0 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-volatile-reader](ms-reopen-volatile-reader/scenario.json) | Put INDIRECT in one reader and compare its opening value with a direct reader beside it. | 28 | 0 |
| [Microsoft / Floating-point arithmetic in Excel](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) | [ms-reopen-volatile-source](ms-reopen-volatile-source/scenario.json) | Put INDIRECT in the source so the saved zero can be replaced during opening. | 0 | 0 |

### What DCOUNT sees after clearing a record, growing a spill or reopening a book

[Microsoft’s DCOUNT documentation](https://support.microsoft.com/en-us/excel/functions/dcount-function) distinguishes counting matching records with the field argument omitted from counting numbers in a named field. [Contextures](https://www.contextures.com/xladvfilter02.html) and [Ablebits](https://www.ablebits.com/office-addins-blog/advanced-filter-excel-criteria-range-examples/) describe criteria on the same row and relative formula criteria. We tested those ideas with worksheet database functions. The [database code](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/catalogue/database.rs#L213-L241) and [last used row calculation](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-engine/src/read.rs#L3397-L3438) suggested comparing an edit inside the list with changes to a spill beside it. These experiments extend [outside-dcount](outside-dcount/scenario.json).

- **When B5 was entered.** In `ms-dbedit-entered` the count starts at 1. Enter 9 in B5 and it becomes 4. Clear B5 and Excel still shows 4 while DNA Calc shows 1. Ordinary calculation leaves that difference. Changing A2 restores agreement at 1. In `ms-dbedit-saved` the same 9 was in the file at open. Both still show 4 after clearing B5. Changing A2 now gives 1 in Excel and 4 in DNA Calc, even after full calculation and rebuild. Keeping another entry in H6 removes the discrepancy.
- **Deleting the row.** In `ms-dbedit-deleted` deleting row 5 leaves 4 in Excel and 3 in DNA Calc. Changing A2 gives 1 and 3. The blank-key criterion in `ms-dbedit-blankkeys` also distinguishes how many rows the engines include after clearing B5. In manual mode, calculating F1 alone after the clear agrees for a newly entered B5 and differs for a saved B5.
- **Growing spill.** In `ms-dbedit-growing`, H2 spills `SEQUENCE(J1)` beside two records. K1 contains `=DCOUNT(A1:B20,,E1:E2)+H2*0`. Change J1 from 2 to 7. Both spills reach row 8 and H2 remains 1. Excel counts 7 and DNA Calc counts 2. Ordinary calculation leaves the difference. Writing 7 again restores agreement. Without the reference to H2, or reading J1 directly instead, both counts initially stay at 2. Supplying field 1 counts the two numeric keys throughout. In `ms-dbedit-last`, K1 reads H7. After shrinking the spill to three rows and repeating the new size, Excel still reports 7 while DNA Calc reports 3. Full calculation restores agreement.
- **Scope and order.** In manual mode `ms-dbedit-manualboth` calculates H1:K3 together. K1 reads `SUM(H2#)*0` alongside the count and gives 7 in Excel and 2 in DNA Calc. Calculating H2 first and K1 separately gives 7 in both. Row-major order gives 2 in both. In `ms-dbedit-frommany`, shrinking a spill saved at seven rows leaves both counts at 7 initially. Full calculation gives 2 in Excel and 7 in DNA Calc.
- **Saved rounding overflow.** [ROUND](https://support.microsoft.com/en-us/excel/functions/round-function) accepts negative digit counts. [Microsoft describes overflow](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/floating-point-arithmetic-inaccurate-result) as #NUM!, and [TYPE](https://support.microsoft.com/en-us/excel/functions/type-function) distinguishes numbers from errors. In `ms-dbedit-cached`, the saved worksheet XML holds #NUM! for C2, `=ROUND(8E+307*2,-308)`, and 1 for D1, `=TYPE(C2)`. Excel opens with those readings. DNA Calc produces its [special overflow number](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-value/src/value.rs#L930-L945) (`7ff1ccf385ebc8a0`) and TYPE 1.
- **Old and new readers.** Select Ax in F2. Excel gives 0 for DCOUNT, #NUM! for DGET and 42 for IFERROR on that result. DNA Calc gives 1 and passes the overflow number through both formulas. Entering a fresh `=TYPE(C2)` in H1 gives 16 in Excel alongside the existing 1 in D1. DNA Calc gives 1 in both. Calculating the readers in manual mode changes D1 to 16 in Excel. Calculating C2 and then the old readers restores agreement there. H1 catches up on switching back to automatic. Even writing Ax over Ax in `ms-dbedit-samekey` changes the Excel count from 1 to 0. Full calculation before selection and writing 8 over 8 in the rounding input both restore agreement. A smaller operand and the error from `10^309` agree throughout. This is a difference between the saved value and fresh calculation.

```powershell
cargo xtask scenario --case ms-dbedit-amount --case ms-dbedit-beside --case ms-dbedit-beyond --case ms-dbedit-blankkeys --case ms-dbedit-cached --case ms-dbedit-criteria --case ms-dbedit-deleted --case ms-dbedit-entered --case ms-dbedit-finite --case ms-dbedit-frommany --case ms-dbedit-fullfirst --case ms-dbedit-growing --case ms-dbedit-input --case ms-dbedit-last --case ms-dbedit-manualboth --case ms-dbedit-manualfirst --case ms-dbedit-manualnew --case ms-dbedit-manualsaved --case ms-dbedit-ordinary --case ms-dbedit-roworder --case ms-dbedit-sameinput --case ms-dbedit-samekey --case ms-dbedit-saved --case ms-dbedit-without --out target/database-recalculation
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 24 workbooks and 243 states. Of 945 formula readings, 804 matched and 141 differed. A fresh Excel session reproduced all 243 states in 24 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-amount](ms-dbedit-amount/scenario.json) | Supply the key field to count numeric entries only. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-beside](ms-dbedit-beside/scenario.json) | Clear a referenced cell in the same row outside the database. | 4 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-beyond](ms-dbedit-beyond/scenario.json) | Keep a value below the cleared row outside the database. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-blankkeys](ms-dbedit-blankkeys/scenario.json) | Use a relative formula criterion to count blank keys after clearing the saved entry. | 4 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-cached](ms-dbedit-cached/scenario.json) | Select the saved rounding result, enter another TYPE reader and recalculate the readers and source separately. | 69 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-criteria](ms-dbedit-criteria/scenario.json) | Count only blank keys using a formula criterion. | 2 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-deleted](ms-dbedit-deleted/scenario.json) | Delete the saved row instead of clearing its contents. | 8 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-entered](ms-dbedit-entered/scenario.json) | Enter B5 after opening, clear it and change the first record. | 4 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-finite](ms-dbedit-finite/scenario.json) | Round a smaller operand that stays within binary64 range. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-frommany](ms-dbedit-frommany/scenario.json) | Start with a seven-row spill in the saved book, then shrink it and run full calculation. | 1 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-fullfirst](ms-dbedit-fullfirst/scenario.json) | Run a full calculation before selecting the rounded value. | 2 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-growing](ms-dbedit-growing/scenario.json) | Read the constant first value of the spill while the spill grows below the list. | 2 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-input](ms-dbedit-input/scenario.json) | Read the requested height directly instead of the spill. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-last](ms-dbedit-last/scenario.json) | Read a cell that enters and leaves the spill. | 3 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-manualboth](ms-dbedit-manualboth/scenario.json) | Calculate the spill and count together in a single rectangle. | 1 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-manualfirst](ms-dbedit-manualfirst/scenario.json) | Calculate the spill first and its reader in a separate request. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-manualnew](ms-dbedit-manualnew/scenario.json) | Clear the new entry in manual mode and calculate the count alone. | 2 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-manualsaved](ms-dbedit-manualsaved/scenario.json) | Clear the saved entry in manual mode and calculate the count alone. | 7 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-ordinary](ms-dbedit-ordinary/scenario.json) | Use the ordinary numeric error from 10^309 in the same sequence. | 0 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-roworder](ms-dbedit-roworder/scenario.json) | Calculate the rectangle in row-major order. | 0 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-sameinput](ms-dbedit-sameinput/scenario.json) | Write 8 over the existing 8 in the rounding input, then cross the overflow boundary and return. | 9 | 0 |
| [Microsoft / TYPE function](https://support.microsoft.com/en-us/excel/functions/type-function) | [ms-dbedit-samekey](ms-dbedit-samekey/scenario.json) | Start with the overflow selected and write the same criterion again. | 19 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-saved](ms-dbedit-saved/scenario.json) | Start with B5 already in the saved workbook, then perform the same clear and edit. | 4 | 0 |
| [Microsoft / DCOUNT function](https://support.microsoft.com/en-us/excel/functions/dcount-function) | [ms-dbedit-without](ms-dbedit-without/scenario.json) | Omit the spill reference from the same count. | 0 | 0 |

### Forecasts with uneven timestamps and missing observations

[Microsoft’s Excel 2016 article](https://www.microsoft.com/en-us/copilot/blog/2015/10/06/one-click-forecasting-in-excel-2016/) explains automatic seasonality and confidence intervals. [Excel Off The Grid](https://exceloffthegrid.com/how-to-forecast-seasonality-in-excel/) illustrates the choice between interpolating missing observations and filling them with zero. The worksheets below use [FORECAST.ETS](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function), [STAT option 8](https://support.microsoft.com/en-us/excel/functions/forecast-ets-stat-function) for the detected step and [CONFINT](https://support.microsoft.com/en-us/excel/functions/forecast-ets-confint-function) for the radius. We chose the edits and boundaries after reading DNA Calc’s [interval test](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/catalogue/statistics/ets.rs#L307-L312) and [gap filling](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/catalogue/statistics/ets.rs#L849-L897).

- **Exact step boundaries.** In `ms-fitedit-upper` the dates are 4, 15, 25 and 47. Excel reports a step of 10 and forecasts 9.5 at 92. DNA Calc gives #NUM! for both. The first gap is exactly 110% of the step. Moving the first date by `2^-49` in either direction restores agreement, on a number to one side and #NUM! to the other. The lower case crosses 90%. Reversing the timeline retains the difference. Extending the run of regular observations removes it.
- **An extra day in a gap.** In `ms-fitedit-yearly` the values 1, 2, 4 and 5 have gaps of 365, 731 and 365 days. Both engines report a step of 365. Excel forecasts 5.123287671232877 and reports a zero radius. DNA Calc forecasts 5.1232748120191145 and reports a radius near 0.00045. Filling with zero restores agreement. Moving the gap to the end or doubling the spacing still produces a difference. The half-year control agrees.
- **Same step, different forecast.** In `ms-fitedit-yearstep`, a 360-day step with one observation missing yields 5.123287671232877 in Excel and 5.125 in DNA Calc, even though both report a step of 360 and a zero radius. The answers also differ at 350, 351 and 362 days. They agree at 349 and 363. The same sequence of step changes agrees throughout with no gap.
- **Last weekday of the month.** Clear 30 June 2023 in `ms-fitedit-workday`. Both engines change the reported step from 30 to 31. Excel still forecasts 11.451612903225806 with a zero radius. DNA Calc gives 11.452489178909067 with a positive radius. Omitting the first observation restores agreement. Extending through February 2024 exposes a difference even with zero filling.

```powershell
cargo xtask scenario --case ms-fitedit-continuous --case ms-fitedit-endgap --case ms-fitedit-halfyear --case ms-fitedit-longer --case ms-fitedit-lower --case ms-fitedit-twoyears --case ms-fitedit-unsorted --case ms-fitedit-upper --case ms-fitedit-workday --case ms-fitedit-worklong --case ms-fitedit-workshort --case ms-fitedit-yearly --case ms-fitedit-yearstep --out target/forecast-intervals
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 13 workbooks and 114 states. Of 565 formula readings, 434 matched and 131 differed. A fresh Excel session reproduced all 114 states in 13 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-continuous](ms-fitedit-continuous/scenario.json) | Use the same spacings with no missing observation. | 0 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-endgap](ms-fitedit-endgap/scenario.json) | Move the extra day and missing observation to the final interval. | 20 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-halfyear](ms-fitedit-halfyear/scenario.json) | Repeat the extra-day gap at half-year spacing. | 0 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-longer](ms-fitedit-longer/scenario.json) | Extend the history with a second run of regular intervals. | 0 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-lower](ms-fitedit-lower/scenario.json) | Cross the corresponding 90 percent boundary. | 18 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-twoyears](ms-fitedit-twoyears/scenario.json) | Test the same extra day with a two-year step. | 20 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-unsorted](ms-fitedit-unsorted/scenario.json) | Supply the upper boundary inputs in reverse time order. | 18 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-upper](ms-fitedit-upper/scenario.json) | Move the first gap just inside and outside 110 percent of the inferred step. | 18 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-workday](ms-fitedit-workday/scenario.json) | Clear the June date in ten monthly observations taken on the last weekday, then restore it. | 4 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-worklong](ms-fitedit-worklong/scenario.json) | Extend the monthly history through February and compare both completion modes. | 6 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-workshort](ms-fitedit-workshort/scenario.json) | Remove the first observation before making the same gap. | 0 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-yearly](ms-fitedit-yearly/scenario.json) | Leave a 731-day gap, change completion, then shorten the gap by one day. | 20 | 0 |
| [Microsoft / FORECAST.ETS function](https://support.microsoft.com/en-us/excel/functions/forecast-ets-function) | [ms-fitedit-yearstep](ms-fitedit-yearstep/scenario.json) | Change the spacing around one missing year and compare the forecast with the reported step. | 7 | 0 |

### When XIRR stops and when a date edit reaches a reader

Microsoft describes [XIRR](https://support.microsoft.com/en-us/excel/functions/xirr-function) as a search from a guess with a limit of 100 tries. Both XIRR and [XNPV](https://support.microsoft.com/en-us/excel/functions/xnpv-function) report #NUM! for dates before the first date. The [DNA Calc search](https://github.com/DnaCalc/DnaCalc/blob/588c3093ff7ac2e9d9e432896da5049fc68d2192/crates/calc-func/src/ported/cashflow_rate_family.rs#L709-L788) compares the interval width with `1E-8*(1+2*ABS(midpoint))`. The equality cases below are our experiments.

- **One more halving.** Open `ms-flowedit-width` with amounts −1 and 1 a year apart. Both engines read the guess `1E-8/(1-1E-8)` as `3e45798ee5cae28e`. Excel returns a quarter of it (`3e25798ee5cae28e`) and DNA Calc half (`3e35798ee5cae28e`). Moving the guess one binary64 step either way restores agreement. Returning to the original guess brings the difference back. IRR agrees. The sign, upper and later cases test a negative guess, a root above the first midpoint and a later interval away from zero.
- **A number or an error.** In `ms-flowedit-tries`, multiply that guess by `2^98`. Excel returns #NUM! and DNA Calc returns `3e35798ee5cae28e`. With exponent 97 both return numbers with different bits. With 99 both give #NUM!. In the spill case, passing the whole row reference `C2#` as the guess gives #VALUE! in both engines. MAP exposes the difference at just the threshold. It moves from D4 to C4 and then E4 as the guesses change. The eight differing spill cells are reported separately from their formula anchors.
- **Which date changes.** With [one workbook iteration](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel), A3 uses `=IFERROR(XIRR(A1:A3,B1:B3),7)`. D1 and D5 read A3. In `ms-flowedit-serials`, set B2 to −1. Both engines show 7 in A3 and D5. Excel shows 7 in D1 while DNA Calc shows the previous A3 (`3fb9d5acb3333334`). Calculate again and D1 agrees. Compare the same edits in `ms-flowedit-serialspv`. At −0.5 and 2958466 both functions show this discrepancy. At zero or one day before the start, both engines lag in D1 with XIRR. With XNPV only DNA Calc lags. Moving the edit to B3 or allowing a second iteration removes the difference.
- **Scope and order.** With manual calculation in `ms-flowedit-partial`, calculating A3 alone leaves the old number in DNA Calc while Excel shows 7. Calculating D1 next exposes that difference there. Calculating the sheet updates A3 in both engines and leaves D1 behind in DNA Calc. Row-major calculation agrees. The error cases change the amount or date in the preceding pair and then put the feedback in B3 to compare an error in A2 with an error in A3. See also [the earlier circular reader tests](#when-a-formula-stops-using-its-own-value).

```powershell
cargo xtask scenario --case ms-flowedit-amounterror --case ms-flowedit-datecell --case ms-flowedit-double --case ms-flowedit-firsterror --case ms-flowedit-last --case ms-flowedit-lastamount --case ms-flowedit-lastpv --case ms-flowedit-later --case ms-flowedit-partial --case ms-flowedit-rowmajor --case ms-flowedit-serials --case ms-flowedit-serialspv --case ms-flowedit-sheet --case ms-flowedit-sign --case ms-flowedit-spill --case ms-flowedit-tries --case ms-flowedit-upper --case ms-flowedit-width --out target/cashflow-edits
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 18 workbooks and 179 states. Of 603 formula readings, 504 matched and 99 differed. A fresh Excel session reproduced all 179 states in 18 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-amounterror](ms-flowedit-amounterror/scenario.json) | Put the error in the amount of the preceding pair. | 1 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-datecell](ms-flowedit-datecell/scenario.json) | Put the feedback in the last date and change the preceding amount. | 1 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-double](ms-flowedit-double/scenario.json) | Allow a second iteration for the same negative date. | 0 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-firsterror](ms-flowedit-firsterror/scenario.json) | Replace the preceding date with an error and restore it. | 1 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-last](ms-flowedit-last/scenario.json) | Change the date paired with the circular amount itself. | 0 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-lastamount](ms-flowedit-lastamount/scenario.json) | Keep the feedback in the last date and change its paired amount. | 0 | 0 |
| [Microsoft / XNPV function](https://support.microsoft.com/en-us/excel/functions/xnpv-function) | [ms-flowedit-lastpv](ms-flowedit-lastpv/scenario.json) | Move the last date before the start in XNPV. | 0 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-later](ms-flowedit-later/scenario.json) | Shift the search away from zero and change which side of a later midpoint contains the rate. | 6 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-partial](ms-flowedit-partial/scenario.json) | Calculate the circular amount alone and then the earlier reader. | 4 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-rowmajor](ms-flowedit-rowmajor/scenario.json) | Calculate the circular amount in row-major order. | 0 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-serials](ms-flowedit-serials/scenario.json) | Compare serial -1, a negative fraction, zero, the day before the start and a date past the calendar. | 3 | 0 |
| [Microsoft / XNPV function](https://support.microsoft.com/en-us/excel/functions/xnpv-function) | [ms-flowedit-serialspv](ms-flowedit-serialspv/scenario.json) | Use the same serials with XNPV and a fixed rate. | 5 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-sheet](ms-flowedit-sheet/scenario.json) | Calculate the sheet after a manual date edit. | 1 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-sign](ms-flowedit-sign/scenario.json) | Reverse the guess, then compare a same-day pair and a one-day gap. | 14 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-spill](ms-flowedit-spill/scenario.json) | Compare a spilled row of adjacent guesses with MAP and a scalar reader in manual mode. | 17 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-tries](ms-flowedit-tries/scenario.json) | Double the guess across the point where XIRR changes from a number to an error. | 13 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-upper](ms-flowedit-upper/scenario.json) | Move the second amount so the rate is in the upper part of the first interval. | 18 | 0 |
| [Microsoft / XIRR function](https://support.microsoft.com/en-us/excel/functions/xirr-function) | [ms-flowedit-width](ms-flowedit-width/scenario.json) | Move the guess one binary64 step to either side and return to the middle. | 15 | 0 |

### When a what-if data table reads another result

[Charles Williams](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) describes evaluating a model with substituted input values. [Microsoft](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) explains that Excel allows a data table to depend on its own results. These tests measure which values are visible after each edit. The following sequences come from the saved workbooks.

- **A second table reads the first.** In `cw-triallink-series`, D2 changes from 8 to 11 and the dependent model K1 changes from 18 to 21. With trial input 4, Excel leaves K2 at 12 and DNA Calc gives 15. Across four consecutive edits to A3, K2 reads 12, 16, 16, 18 in Excel and 15, 16, 17, 18 in DNA Calc. Replacing D2 in the second model with the equivalent `C2+A3` restores agreement. In `again` and `outside`, repeating the same entry or editing an unrelated cell lets K2 catch up. In manual mode the first ordinary calculation leaves 12 versus 15. A second calculation agrees. Requesting full calculation first gives 15 in both engines. Both orders of creating the tables during replay show the difference when the shared input changes.
- **A model reads its own first result.** In `ms-trialself-first`, the model starts at 7 and the trials at 8 and 9. Replace `=A1+5` with `=A1+D2`. Excel now reports 13 for the model and 11 and 15 for its trials. DNA Calc reports 0 and retains 8 and 9. Ordinary calculation leaves those readings unchanged. Full calculation and rebuild advance the Excel values again. Restoring the original formula restores agreement. With one iteration enabled the first pair of trial results matches, but the model gives 13 versus 10.
- **Which trial is read.** With the same two inputs of 3 and 4, `ms-trialself-after` reads the second result only during the first trial. Excel gives 10 in D2 and DNA Calc gives 5. Reading the first result during the second trial agrees. In `ms-trialself-trial` only the first trial reads itself, so the ordinary model agrees while D2 gives 9 versus 8. Changing that trial input from 3 to 5 clears the difference.

Counts include dependents and repeated observations. No VBA or add-ins are required.

```powershell
cargo xtask scenario --case cw-triallink-again --case cw-triallink-direct --case cw-triallink-first --case cw-triallink-full --case cw-triallink-manual --case cw-triallink-names --case cw-triallink-outside --case cw-triallink-second --case cw-triallink-series --case cw-triallink-sheet --case cw-triallink-trials --case ms-trialself-after --case ms-trialself-before --case ms-trialself-both --case ms-trialself-defined --case ms-trialself-first --case ms-trialself-horizontal --case ms-trialself-last --case ms-trialself-manual --case ms-trialself-one --case ms-trialself-ordinary --case ms-trialself-other --case ms-trialself-plain --case ms-trialself-sum --case ms-trialself-trial --case ms-trialself-two --case ms-trialself-zero --out target/trial-results
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `588c3093ff7a` were compared across 27 workbooks and 236 states. Of 1,308 formula readings, 1,054 matched and 254 differed. A fresh Excel session reproduced all 236 states in 27 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-again](cw-triallink-again/scenario.json) | Enter the same model input twice, then change it again. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-direct](cw-triallink-direct/scenario.json) | Replace the reference to the first result with its arithmetic equivalent. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-first](cw-triallink-first/scenario.json) | Create the source table first and edit the input used by both models. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-full](cw-triallink-full/scenario.json) | Request full calculation immediately after the manual edit. | 3 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-manual](cw-triallink-manual/scenario.json) | Calculate twice after a manual edit and then return to automatic mode. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-names](cw-triallink-names/scenario.json) | Read the first result through a defined name inside a LAMBDA. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-outside](cw-triallink-outside/scenario.json) | Edit an unrelated cell between model edits. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-second](cw-triallink-second/scenario.json) | Create the dependent table first and edit the input used by both models. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-series](cw-triallink-series/scenario.json) | Change the first model four times in succession. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-sheet](cw-triallink-sheet/scenario.json) | Request worksheet calculation immediately after the manual edit. | 6 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-triallink-trials](cw-triallink-trials/scenario.json) | Change a trial value instead of the model. | 6 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-after](ms-trialself-after/scenario.json) | Read the later trial in the first trial. | 6 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-before](ms-trialself-before/scenario.json) | Read an earlier trial in the second trial. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-both](ms-trialself-both/scenario.json) | Use a two-input table and read the top left result. | 24 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-defined](ms-trialself-defined/scenario.json) | Read the first result through a workbook name. | 20 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-first](ms-trialself-first/scenario.json) | Add the first result to the input, change the first trial and restore the original model. | 20 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-horizontal](ms-trialself-horizontal/scenario.json) | Use a row input and read the first result across the table. | 16 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-last](ms-trialself-last/scenario.json) | Add the last result to the input instead. | 20 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-manual](ms-trialself-manual/scenario.json) | Calculate only the table range after changing the model in manual mode. Then calculate the workbook. | 11 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-one](ms-trialself-one/scenario.json) | Repeat the first-result edit with one iteration enabled. | 17 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-ordinary](ms-trialself-ordinary/scenario.json) | Read the first result only at the ordinary input value. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-other](ms-trialself-other/scenario.json) | Read the first result of an independent output in the same table. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-plain](ms-trialself-plain/scenario.json) | Read the same initial value from a cell outside the table. | 0 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-sum](ms-trialself-sum/scenario.json) | Read both results while the table is being evaluated. | 20 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-trial](ms-trialself-trial/scenario.json) | Read the first result only during its own trial, then change that trial. | 4 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-two](ms-trialself-two/scenario.json) | Repeat the first-result edit with two iterations enabled. | 19 | 0 |
| [Microsoft / Excel Recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-trialself-zero](ms-trialself-zero/scenario.json) | Multiply the first result by zero before adding it to the input. | 20 | 0 |

### When a formula stops using its own value

[Charles Williams](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) describes using IF to disable a circular reference. Microsoft describes [iteration limits](https://support.microsoft.com/en-us/excel/remove-or-allow-a-circular-reference-in-excel) and [AGGREGATE](https://support.microsoft.com/en-us/excel/functions/aggregate-function), where function 15 selects SMALL and option 6 ignores errors. We varied which cells read the result, their position and the scope of calculation. The [DNA Calc sweep order](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/recalc.rs#L6158-L6173) suggested comparing earlier and later readers. The observations below are from the tests.

- **A text rank and a numeric rank.** In `ms-distedit-rank`, A3 is 7, A4 contains `=AGGREGATE(15,6,A3:A4,B1)` and D1 reads A4. Changing B1 from 2 to `bad` makes A4 return #VALUE! in both engines. Excel immediately shows #VALUE! in D1. DNA Calc still shows 7 until the next calculation. With rank 0 both engines show #NUM! in A4 and keep 7 in D1 for that step. Moving the reader to D4 or building the range with INDIRECT removes the discrepancy. The text edit still differs with 100 iterations, including with SMALL directly.
- **Switching off an increment.** With one iteration, `cw-loopoff-switch` starts A4 at 4, switches on the increment and calculates once more to reach 6. Switching it off returns A4 to 4. Excel shows 4 in D1 and 14 in D2. DNA Calc shows 6 and 16. Both agree in D4 and A5. Another calculation restores agreement. Allowing two iterations removes this difference. In the IFS control both engines keep the previous value in D1 on that edit. In `cw-loopoff-sheets` both readers on Before differ on reset and both on Later agree.
- **Which cell is stale.** In manual mode after the text edit, calculating the sheet or requesting full calculation gives the new error in A4 in both engines. The earlier reader still differs. Calculating A4 alone with Range.Calculate leaves A4 itself at 7 in DNA Calc while Excel shows #VALUE!. Calculating the readers then exposes the difference even below A4. The row-major calculation of A4 agrees. In `ms-distedit-range`, the next application calculation updates A4 and the following one updates D1. The IF loop shows the same pattern with 4 versus 5 in A4.

The same edit can affect several downstream cells. Repeated readings count separately in the table.

```powershell
cargo xtask scenario --case cw-loopoff-choose --case cw-loopoff-ifs --case cw-loopoff-index --case cw-loopoff-manual --case cw-loopoff-multi --case cw-loopoff-range --case cw-loopoff-sheets --case cw-loopoff-switch --case cw-loopoff-two --case ms-distedit-block --case ms-distedit-chain --case ms-distedit-direct --case ms-distedit-full --case ms-distedit-hundred --case ms-distedit-indirect --case ms-distedit-percentile --case ms-distedit-range --case ms-distedit-rank --case ms-distedit-rowmajor --case ms-distedit-same --case ms-distedit-selector --case ms-distedit-sheet --case ms-distedit-small --case ms-distedit-small100 --case ms-distedit-zero --out target/loop-reset
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 25 workbooks and 215 states. Of 883 formula readings, 818 matched and 65 differed. A fresh Excel session reproduced all 215 states in 25 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-choose](cw-loopoff-choose/scenario.json) | Switch between the reset value and the increment with CHOOSE. | 4 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-ifs](cw-loopoff-ifs/scenario.json) | Use IFS to choose the reset value or the increment. | 0 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-index](cw-loopoff-index/scenario.json) | Select either a constant or the formula itself through INDEX. | 4 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-manual](cw-loopoff-manual/scenario.json) | Turn off the loop and calculate twice in manual mode. | 2 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-multi](cw-loopoff-multi/scenario.json) | Break a loop that passes through a second cell. | 2 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-range](cw-loopoff-range/scenario.json) | Turn off the loop and calculate just its formula before the readers. | 7 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-sheets](cw-loopoff-sheets/scenario.json) | Read the loop from sheets before and after its own sheet. | 6 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-switch](cw-loopoff-switch/scenario.json) | Turn a one-cell loop off. Compare readers above, beside and below it. | 4 | 0 |
| [Charles Williams / Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) | [cw-loopoff-two](cw-loopoff-two/scenario.json) | Allow two iterations with the same switch and readers. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-block](ms-distedit-block/scenario.json) | Calculate the rectangle containing the formula and all dependents. | 9 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-chain](ms-distedit-chain/scenario.json) | Change a valid rank to an error, then follow IFERROR, ISNUMBER and a second dependent. | 8 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-direct](ms-distedit-direct/scenario.json) | End the input range one row before the formula. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-full](ms-distedit-full/scenario.json) | Start with a full recalculation after the edit in manual mode. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-hundred](ms-distedit-hundred/scenario.json) | Allow 100 iterations before changing the rank to text. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-indirect](ms-distedit-indirect/scenario.json) | Build the same self-reference with INDIRECT. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-percentile](ms-distedit-percentile/scenario.json) | Change an inclusive percentile to an error, then restore the fraction. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-range](ms-distedit-range/scenario.json) | Calculate the formula alone and then the dependents. | 6 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-rank](ms-distedit-rank/scenario.json) | Replace rank 2 with text and read the result from an earlier row. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-rowmajor](ms-distedit-rowmajor/scenario.json) | Calculate the formula alone in row-major order and then the dependents. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-same](ms-distedit-same/scenario.json) | Read the same result from a later column in the same row. | 0 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-selector](ms-distedit-selector/scenario.json) | Edit the function number while holding the rank fixed. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-sheet](ms-distedit-sheet/scenario.json) | In manual mode calculate the worksheet, then the dependents. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-small](ms-distedit-small/scenario.json) | Use SMALL directly with the same range calculation. | 6 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-small100](ms-distedit-small100/scenario.json) | Repeat the text edit with SMALL and up to 100 iterations, including a return from an error. | 1 | 0 |
| [Microsoft / AGGREGATE function](https://support.microsoft.com/en-us/excel/functions/aggregate-function) | [ms-distedit-zero](ms-distedit-zero/scenario.json) | Replace rank 2 with the number zero instead. | 0 | 0 |

### GROUPBY and PIVOTBY after a key changes

Microsoft documents [GROUPBY sorting and subtotal depth](https://support.microsoft.com/en-us/excel/functions/groupby-function) and [PIVOTBY axes and relative totals](https://support.microsoft.com/en-us/excel/functions/pivotby-function). These are worksheet formulas. The label experiments also probe the [first spelling rule in DNA Calc](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-func/src/catalogue/grouping.rs#L511-L540). The following results come from the fixtures.

- **One key edit changes a subtotal.** In `sum`, all three rows have the same parent. Change B3 from X to Z, leaving the values at 10^16, 1 and −10^16. The children now sort as X, Y, Z. Excel returns 0 for the parent subtotal in I5 and DNA Calc returns 1. Both grand totals and both direct sums are 0. Full calculation preserves the split. Restoring X removes it. The single-field control agrees.
- **Order inside a subtotal.** In `trace`, TEXTJOIN exposes the values passed to the LAMBDA. Excel gives `8-1-4` for the parent and DNA Calc gives `8-4-1`. Both grand totals read `8-1-4`. The other probes cover positive values, statistics, two levels of subtotals, range calculation, masks and both PIVOTBY axes. In `positive`, the subtotal of 10^16, 1 and 2 is `4341c37937e08001` in Excel and `4341c37937e08002` in DNA Calc (binary64 hex). In `percent` the share in I6 is exactly 1 in Excel and `3ff0000000000001` in DNA Calc, even though `=I6=1` is TRUE in both.
- **Sorting without displayed subtotals.** In `numericgroup0`, a second parent has a single value of 0.5. After the same key edit Excel places b first and DNA Calc places a first. PIVOTBY also differs for row sorting with subtotals off. For column sorting, the first labels agree with subtotals off and diverge with subtotals on.
- **Spelling of parent and child labels.** In `parent`, change the second b to B. Its child X sorts ahead of Y. Excel displays B on both rows and DNA Calc displays b. Moving Y ahead of X by changing it to V restores agreement. In `child`, distinct parents have children x and X. Excel preserves both spellings and DNA Calc repeats x. Both ordinary sums are 3, but filtering the amounts with EXACT gives 1 in Excel and 3 in DNA Calc. Giving both rows the same parent restores agreement. The separate-axis control agrees.

Counts below include spill anchors when a spill member differs. Repeated observations and dependent formulas can reflect the same discrepancy.

```powershell
cargo xtask scenario --case ms-groupedit-axes --case ms-groupedit-child --case ms-groupedit-columns --case ms-groupedit-first --case ms-groupedit-levels --case ms-groupedit-manual --case ms-groupedit-mask --case ms-groupedit-numericcol0 --case ms-groupedit-numericcol2 --case ms-groupedit-numericgroup0 --case ms-groupedit-numericrow0 --case ms-groupedit-parent --case ms-groupedit-percent --case ms-groupedit-pivotcolumn --case ms-groupedit-pivotrow --case ms-groupedit-pivotsort --case ms-groupedit-positive --case ms-groupedit-rank --case ms-groupedit-rows --case ms-groupedit-scope --case ms-groupedit-singleton --case ms-groupedit-sort --case ms-groupedit-statistics --case ms-groupedit-sum --case ms-groupedit-table --case ms-groupedit-trace --out target/grouped-subtotals
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 26 workbooks and 184 states. Of 660 formula readings, 515 matched and 145 differed. A fresh Excel session reproduced all 184 states in 26 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-axes](ms-groupedit-axes/scenario.json) | Keep the two fields on separate axes and change their case. | 0 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-child](ms-groupedit-child/scenario.json) | Change the case of one child under distinct parents. Compare an ordinary sum with a case-sensitive sum. | 6 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-columns](ms-groupedit-columns/scenario.json) | Use the two fields as columns and include subtotals. | 4 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-first](ms-groupedit-first/scenario.json) | Keep the first input child first in the output. | 0 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-levels](ms-groupedit-levels/scenario.json) | Show subtotals above the data at two levels. Drop and restore the middle record. | 6 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-manual](ms-groupedit-manual/scenario.json) | Calculate the spill and its dependents separately before restoring automatic mode. | 13 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-mask](ms-groupedit-mask/scenario.json) | Remove the first row from the calculation, restore it, then exclude the second. | 10 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-numericcol0](ms-groupedit-numericcol0/scenario.json) | Sort the column groups with the column subtotals hidden. | 0 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-numericcol2](ms-groupedit-numericcol2/scenario.json) | Show column subtotals while sorting columns by the sum. | 7 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-numericgroup0](ms-groupedit-numericgroup0/scenario.json) | Sort by the sum without displaying any subtotals. Read the first parent. | 6 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-numericrow0](ms-groupedit-numericrow0/scenario.json) | Sort the row groups with the row subtotals hidden. | 6 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-parent](ms-groupedit-parent/scenario.json) | Change only the case of the second parent, then reorder and merge its children. | 4 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-percent](ms-groupedit-percent/scenario.json) | Compare the parent share with one as the order of positive values changes. | 6 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-pivotcolumn](ms-groupedit-pivotcolumn/scenario.json) | Move the two grouping fields to columns and sort by value. | 6 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-pivotrow](ms-groupedit-pivotrow/scenario.json) | Read a row subtotal under one column and under the total column. | 9 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-pivotsort](ms-groupedit-pivotsort/scenario.json) | Reorder the children of a column label with a change to the sort argument. | 8 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-positive](ms-groupedit-positive/scenario.json) | Keep every value positive and compare SUM and AVERAGE side by side. | 6 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-rank](ms-groupedit-rank/scenario.json) | Sort by the sum. Exchange the highest value without changing either key. | 4 | 0 |
| [Microsoft / PIVOTBY function](https://support.microsoft.com/en-us/excel/functions/pivotby-function) | [ms-groupedit-rows](ms-groupedit-rows/scenario.json) | Use the two fields as rows and include subtotals. | 4 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-scope](ms-groupedit-scope/scenario.json) | Recalculate just the GROUPBY anchor, then its readers and finally the entire workbook. | 13 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-singleton](ms-groupedit-singleton/scenario.json) | Use a single field and change the unused child key before editing a value. | 0 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-sort](ms-groupedit-sort/scenario.json) | Reverse the child sort with a cell edit and read the subtotal label. | 4 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-statistics](ms-groupedit-statistics/scenario.json) | Compare population variance and standard deviation after a change to the child order. | 2 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-sum](ms-groupedit-sum/scenario.json) | Split one child by editing its key. Compare the parent subtotal, grand total and direct sum. | 9 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-table](ms-groupedit-table/scenario.json) | Switch to a table relationship and collapse both rows into one group. | 6 | 0 |
| [Microsoft / GROUPBY function](https://support.microsoft.com/en-us/excel/functions/groupby-function) | [ms-groupedit-trace](ms-groupedit-trace/scenario.json) | Expose the order of values sent to a subtotal with TEXTJOIN. Reverse the child sort. | 6 | 0 |

### When a second COUNTIFS condition changes FORMULATEXT

Microsoft describes how [Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) translate implicit intersection and how [FORMULATEXT](https://support.microsoft.com/en-us/excel/functions/formulatext-function) returns the formula as text. The following boundaries come from these workbooks. The scenario operation `type` assigns a formula through Range.Formula. The operation `formula` uses Range.Formula2.

- **One condition versus two.** In `positive`, both engines read back `=SUM(COUNTIFS(A1:A4,@D1:D3))` after the first `type`. Adding `B1:B4,">0"` admits every row. The total stays at 2. Excel returns `=SUM(COUNTIFS(A1:A4,@D1:D3,B1:B4,">0"))` in G1 while DNA Calc omits the `@`. H1 reads 39 in Excel and 38 in DNA Calc. Removing the condition restores agreement and placing it first repeats the difference.
- **Position of the operator.** In `pair`, Excel marks both criteria on the first legacy assignment. DNA Calc marks neither. The same pattern reaches three criteria and the other conditional aggregates. In `index`, Excel marks the outer `INDEX` even for one condition or the computed array `D1:D3+0`. Both engines agree on `INDEX(D1:D3,2)`. SUMPRODUCT and ROWS also agree when consuming the two-condition counts.
- **Recalculation and recovery.** In `manual` the formula text diverges on assignment. Calculating F1 alone leaves G1 and H1 in agreement. Calculating G1:H1 exposes the difference, with lengths of 41 and 39. Copy and fill carry the difference through a full calculation. Assigning through Formula2 restores agreement. The differences in calculated cells are in G (FORMULATEXT) and H (LEN). The aggregate values and spill readings agree. The 80 separate formula text differences in F are excluded from the mismatch counts below.

```powershell
cargo xtask scenario --case ms-criteriaform-consumers --case ms-criteriaform-expressions --case ms-criteriaform-family --case ms-criteriaform-horizontal --case ms-criteriaform-index --case ms-criteriaform-manual --case ms-criteriaform-move --case ms-criteriaform-pair --case ms-criteriaform-positive --case ms-criteriaform-single --case ms-criteriaform-third --out target/conditional-criteria
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 11 workbooks and 100 states. Of 699 formula readings, 543 matched and 156 differed. A fresh Excel session reproduced all 100 states in 11 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-consumers](ms-criteriaform-consumers/scenario.json) | Pass the same counts to SUM, SUMPRODUCT and ROWS. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-expressions](ms-criteriaform-expressions/scenario.json) | Compare intersection inside arithmetic, a conditional reference and a transposed criterion. | 8 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-family](ms-criteriaform-family/scenario.json) | Compare weighted sums, means and extrema with the same two criteria. | 32 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-horizontal](ms-criteriaform-horizontal/scenario.json) | Cross a vertical criterion with a horizontal criterion outside the formula column. | 2 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-index](ms-criteriaform-index/scenario.json) | Select the second element from a reference, a computed array and one or two criteria. | 24 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-manual](ms-criteriaform-manual/scenario.json) | Recalculate the aggregate and its text readers separately in manual mode. | 8 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-move](ms-criteriaform-move/scenario.json) | Copy and fill the same formula through intersecting rows. | 58 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-pair](ms-criteriaform-pair/scenario.json) | Read both criteria and the spill before and after a key changes. | 8 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-positive](ms-criteriaform-positive/scenario.json) | Keep all weights positive. Add a redundant second condition to the legacy formula, then remove it. | 4 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-single](ms-criteriaform-single/scenario.json) | Read the legacy formula for one range and criterion while a key changes. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-criteriaform-third](ms-criteriaform-third/scenario.json) | Add a third array criterion and edit one key. | 6 | 0 |

### Blank fallback cells inside IFNA and IFERROR

The Microsoft pages for [IFNA](https://support.microsoft.com/en-us/excel/functions/ifna-function) and [IFERROR](https://support.microsoft.com/en-us/excel/functions/iferror-function) describe an empty argument cell as empty text. [DNA Calc's evaluation notes](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-fml/src/eval/run.rs#L586-L592) distinguish a blank inside an expression from the result shown in a cell. [PhpSpreadsheet #1977](https://github.com/PHPOffice/PhpSpreadsheet/issues/1977) also raises the distinction between zero and empty text in arithmetic. These experiments vary the fallback, the enclosing function and the order of calculation. The readings below are from our own workbooks.

**Counting the selected range**

* [Two-cell case](ms-emptybranch-count/scenario.json) — B1 is blank, B2 contains 4 and A1 starts at 2. Enter `=NA()` in A1. At step 1 `=COUNT(IFNA(A1,B1:B2))` gives Excel 1 (`3ff0000000000000`) and DNA Calc 2 (`4000000000000000`). IFERROR shows the same difference. Both engines count 1 in the source range and 2 through the separate spill. Entering zero in B1 restores agreement. Clearing it brings the difference back through full calculation. Repairing A1 clears it.
* [Statistics](ms-emptybranch-stats/scenario.json) — for a blank, 4 and 8, AVERAGE and MEDIAN give 6 versus 4, MIN gives 4 versus 0, PRODUCT gives 32 versus 0 and VAR.S gives 8 versus 16. STDEV.S gives `4006a09e667f3bcd` versus `4010000000000000`. SUM agrees. A formula returning empty text in B1 also restores agreement for these readers.
* [Input shape](ms-emptybranch-inputs/scenario.json) — a scalar error or one-cell area exposes the count difference. Two input rows agree. [Fallback shape](ms-emptybranch-shapes/scenario.json) — a single blank agrees. Two blanks give 0 versus 2, including ranges returned by INDEX or CHOOSE. [Adding zero to the range](ms-emptybranch-computed/scenario.json) and [selecting it with IF](ms-emptybranch-selection/scenario.json) are matching controls. The [error comparison](ms-emptybranch-different/scenario.json) shows only IFERROR's count and mean diverging after the input becomes #DIV/0!.

**Range dimensions and calculation order**

* [Positions](ms-emptybranch-positions/scenario.json) — four copies of `=ROWS(IFNA(A1,B1:B3))` give 3 in Excel after the error edit. DNA Calc gives 1 alongside each populated row and #VALUE! below the range. Clearing B2 changes only the second DNA Calc result to #VALUE!. The [nonempty example](ms-emptybranch-size/scenario.json) also shows an extra `@` before the fallback in DNA Calc's FORMULATEXT, even when the input is healthy. Re-entering ROWS through the driver's Formula2 and Formula operations leaves the numerical difference while the error is selected.
* [Manual calculation](ms-emptybranch-manual/scenario.json) — the first numerical difference occurs at step 3 when only the readers are calculated. Calculating the spill anchor and then the readers again leaves the count and mean differences. Zero in B1 removes those two differences on calculation. Clearing B1 and resuming automatic calculation brings them back.

The [two-dimensional test](ms-emptybranch-matrix/scenario.json) also separates dimensions and blank handling. For a two-by-two fallback containing one number, Excel counts one number and three blanks inside the expression. DNA Calc counts four numbers and no blanks. The spill readers agree.

**A fallback returned by LAMBDA**

* [Single cell](ms-emptybranch-lambda/scenario.json) — on the first error edit `=ISREF(LAMBDA(x,IFNA(x,B1))(A1))` gives TRUE versus FALSE. With a blank B1, COUNT gives 0 versus 1 and AVERAGE gives #DIV/0! versus 0. With text `5`, SUM gives 0 versus 5. The direct calls outside LAMBDA agree. The [parameter comparison](ms-emptybranch-parameter/scenario.json) also checks a passed fallback, IFERROR, a forced value, IF and LET. The reference difference persists when the selected cell contains a number.
* [Named function](ms-emptybranch-named/scenario.json) — while the error selects text `5`, replacing IFNA with an explicit IF in the definition makes the named readers agree. Restoring IFNA restores the difference. The inline comparison remains different across both name edits. Repairing the input restores all results.

The replay also reports 106 formula text differences separately from the value, type and error comparisons. These include an extra `@` in the SWITCH control even where the two results agree. The [nested count](ms-emptybranch-count/scenario.json) and [statistics](ms-emptybranch-stats/scenario.json) differences occur with identical formula text. Each count includes repeated observations across steps.

```powershell
cargo xtask scenario --case ms-emptybranch-array --case ms-emptybranch-blankerror --case ms-emptybranch-computed --case ms-emptybranch-count --case ms-emptybranch-different --case ms-emptybranch-inputs --case ms-emptybranch-lambda --case ms-emptybranch-manual --case ms-emptybranch-matrix --case ms-emptybranch-named --case ms-emptybranch-parameter --case ms-emptybranch-positions --case ms-emptybranch-selection --case ms-emptybranch-shapes --case ms-emptybranch-size --case ms-emptybranch-stats --case ms-emptybranch-wrapped --out target/empty-fallbacks
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 17 workbooks and 157 states. Of 1,658 formula readings, 1,407 matched and 251 differed. A fresh Excel session reproduced all 157 states in 17 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-array](ms-emptybranch-array/scenario.json) | Give IFNA two input rows and a three-cell fallback. Check blank handling and the spill during error recovery. | 0 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-blankerror](ms-emptybranch-blankerror/scenario.json) | Change the unused fallback from blank to an error, select it, then repair it. | 8 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-computed](ms-emptybranch-computed/scenario.json) | Force the fallback to numeric values by adding zero before the selection. | 0 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-count](ms-emptybranch-count/scenario.json) | Change a blank fallback cell to zero and back. Compare the nested count with the spilled result and the direct range. | 6 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-different](ms-emptybranch-different/scenario.json) | Compare IFNA and IFERROR with IF, CHOOSE, IFS and SWITCH. Change the error from unavailable to division by zero. | 8 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-inputs](ms-emptybranch-inputs/scenario.json) | Compare a scalar error, a one-cell area, a computed input and a two-row input. Keep NA() as an independent error. | 12 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-lambda](ms-emptybranch-lambda/scenario.json) | Compare a bare fallback with the same IFNA inside LAMBDA. Change the type of the selected cell. | 23 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-manual](ms-emptybranch-manual/scenario.json) | Recalculate the readers before the spill anchor in manual mode. Enter zero and clear it before returning to automatic calculation. | 30 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-matrix](ms-emptybranch-matrix/scenario.json) | Use a two-dimensional range. Compare its dimensions, blank mask and count with the same result read through a spill. | 20 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-named](ms-emptybranch-named/scenario.json) | Change the named function from IFNA to IF and back while the fallback is selected. Compare with the inline call. | 17 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-parameter](ms-emptybranch-parameter/scenario.json) | Pass the fallback by reference, capture it in the body, or force a value. Compare LET, IF and IFERROR. | 22 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-positions](ms-emptybranch-positions/scenario.json) | Place identical ROWS formulas alongside the fallback and beyond its last row. Clear the middle cell and fill it again. | 16 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-selection](ms-emptybranch-selection/scenario.json) | Use IF to select the range or input explicitly. Compare the spill shape and the count with direct readers. | 0 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-shapes](ms-emptybranch-shapes/scenario.json) | Test a single blank, a one-cell area, two blanks, a computed array and references from INDEX and CHOOSE. | 12 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-size](ms-emptybranch-size/scenario.json) | Compare ROWS and COLUMNS over nonempty fallback ranges. Re-enter ROWS through Formula2 and Formula and read the formula text. | 33 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-stats](ms-emptybranch-stats/scenario.json) | Select a blank, 4 and 8. Contrast zero, cleared contents, empty text and a different error. | 14 | 0 |
| [Microsoft / IFNA function](https://support.microsoft.com/en-us/excel/functions/ifna-function) | [ms-emptybranch-wrapped](ms-emptybranch-wrapped/scenario.json) | Compare the result shape inside a lambda with the shape passed out of it. | 30 | 0 |

### A copied range or re-entered reference changes FORMULATEXT and LEN

[Microsoft on FORMULATEXT](https://support.microsoft.com/en-us/excel/functions/formulatext-function) connects its result to the formula bar. These tests read the formula both as reported by the host and through other cells, so that a spelling difference with a calculation consequence can be distinguished from a display difference alone.

**Two sheet names on a range**

* [Copy](ms-reftext-copy/scenario.json) — F1 contains `=SUM(Data!B1:Data!B2)`. On open the DNA Calc formula report quotes the second Data, but the worksheet readers agree. Copy F1 to F2. Both sums at F2 are 24. At step 1 Excel's G2 returns `=SUM(Data!B2:Data!B3)` and DNA Calc's returns `=SUM(Data!B2:B3)`. H2 reads 21 (`4035000000000000`) versus 16 (`4030000000000000`). Changing Data!B3 and calculating in full keep the difference. Retyping the Excel spelling restores agreement. The [single-qualifier control](ms-reftext-short/scenario.json) matches throughout.
* [Absolute references](ms-reftext-absolute/scenario.json) give lengths 25 and 20 even when the source and target ranges denote the same cells. [Quoted names](ms-reftext-quoted/scenario.json) give 33 and 22 for Tax Rate. [Manual copy](ms-reftext-mode/scenario.json) changes the reported formula at step 3 and the readers when G2:H2 is calculated at step 4. [Other endpoints](ms-reftext-operators/scenario.json) distinguish a repeated sheet on two cell addresses from INDEX or XLOOKUP on either side and from a union.

[Fill down and fill right](ms-reftext-fill/scenario.json) both reproduce 21 versus 16. In the [sheet comparison](ms-reftext-other/scenario.json) two explicit copies of the current sheet name also reproduce it. Two different sheet names or no sheet names leave the readers in agreement.

**Entering references through different formula properties**

[Microsoft on Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) describes how implicit intersection can appear as `@`. The driver uses Range.Formula for `type` and Formula2 for `formula`. That distinction is intentional here.

* [Local union](ms-reftext-union/scenario.json) — both engines return `$B$1,$B$2` for CELL. Re-enter the saved formula through Range.Formula at step 1. Excel's FORMULATEXT gives `=@CELL("address",(B1,B2))` and DNA Calc's gives `=CELL("address",(B1,B2))`. LEN gives 25 versus 24. Full calculation preserves the difference. Entering the very same expression through Formula2 restores agreement.
* [Reference shape](ms-reftext-reference/scenario.json) — a direct cell and a plain rectangle agree. The intersection, repeated cell union, XLOOKUP, lookup union and INDEX over multiple areas show the extra character in Excel. The [property comparison](ms-reftext-properties/scenario.json) covers address, row, column, contents, type and format. [Other union readers](ms-reftext-consumers/scenario.json) agree, including AREAS and SUM. These are local references. The [separate refusal for an address on another sheet](ms-lookuprefs-remote/scenario.json) does not account for the results here.
* [Manual lookup](ms-reftext-lookup/scenario.json) — calculate the readers alone at step 6. Excel reports `=@CELL` for XLOOKUP, INDEX with MATCH, INDIRECT and OFFSET. DNA Calc reports the same prefix for OFFSET only. The XLOOKUP formula lengths are 41 and 40. Changing the selected row preserves the differences. Returning to automatic calculation after re-entry through Formula2 clears them.

The 206 value mismatches are in worksheet readers, counted across successive steps. The replay also records 211 formula spelling differences separately. The counts overlap in time and do not represent distinct bugs.

```powershell
cargo xtask scenario --case ms-reftext-absolute --case ms-reftext-consumers --case ms-reftext-copy --case ms-reftext-fill --case ms-reftext-lookup --case ms-reftext-mode --case ms-reftext-operators --case ms-reftext-other --case ms-reftext-properties --case ms-reftext-quoted --case ms-reftext-reference --case ms-reftext-short --case ms-reftext-union --out target/reference-text
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 13 workbooks and 142 states. Of 1,592 formula readings, 1,386 matched and 206 differed. A fresh Excel session reproduced all 142 states in 13 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-absolute](ms-reftext-absolute/scenario.json) | Copy a fully absolute formula over an equivalent, shorter reference. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-reftext-consumers](ms-reftext-consumers/scenario.json) | Compare CELL to other union readers. | 0 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-copy](ms-reftext-copy/scenario.json) | Copy a saved SUM over =0, change a precedent, calculate fully and retype the expected formula. | 8 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-fill](ms-reftext-fill/scenario.json) | Fill down and right from the same source. Read both results and retype the expected formulas. | 8 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-reftext-lookup](ms-reftext-lookup/scenario.json) | In manual mode compare XLOOKUP, INDEX, OFFSET and INDIRECT. Change the selected row and switch to Formula2. | 48 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-mode](ms-reftext-mode/scenario.json) | Copy in manual mode. Calculate just the FORMULATEXT reader and its dependent, then include the source in the calculation. | 10 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-operators](ms-reftext-operators/scenario.json) | Copy ranges with fixed cells, INDEX and XLOOKUP on either side of the colon. Compare with a union. | 16 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-other](ms-reftext-other/scenario.json) | Copy ranges bearing the current sheet name, two different sheet names or no name. | 12 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-reftext-properties](ms-reftext-properties/scenario.json) | Compare address and other CELL properties with a union. | 42 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-quoted](ms-reftext-quoted/scenario.json) | Change a sheet name before copying and after copying. | 10 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-reftext-reference](ms-reftext-reference/scenario.json) | Compare single, area, range operator, intersection, lookup, duplicate and ordered reference forms. | 40 | 0 |
| [Microsoft / FORMULATEXT function](https://support.microsoft.com/en-us/excel/functions/formulatext-function) | [ms-reftext-short](ms-reftext-short/scenario.json) | Copy a range whose sheet appears only once. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-reftext-union](ms-reftext-union/scenario.json) | Switch the same address formula from a saved union to Formula and then Formula2. | 6 | 0 |

### Which addresses does CELL return for a lookup and a union?

[Microsoft's XLOOKUP example 6](https://support.microsoft.com/en-us/excel/functions/xlookup-function) uses lookup results as range endpoints. [CELL](https://support.microsoft.com/en-us/excel/functions/cell-function) describes the address of the first cell. An ordinary range and a union of the same two cells expose a further distinction. [DNA Calc's address code](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-func/src/catalogue/host_facts.rs#L323-L331) explicitly leaves a union on another sheet unmeasured. These refusals represent one unsupported operation.

* [Two cells](ms-lookuprefs-remote/scenario.json) — both engines open with `[book.xlsx]Data!$B$2` for `=CELL("address",Data!B2:B3)`. Enter `=CELL("address",(Data!B2,Data!B3))` instead. At step 1 Excel gives `[book.xlsx]Data!$B$2,$B$3` and DNA Calc refuses the second argument. Ordinary and full calculation retain this result. Restore the colon at step 4 and both agree again. The [local control](ms-lookuprefs-local/scenario.json) has matching values throughout. Both tests also have a separate spelling difference at steps 1–3. The driver uses Range.Formula for `type`. Excel reports `=@CELL(...)` for the entered union and DNA Calc reports `=CELL(...)`. The six text comparisons are separate from the refusals. The saved unions in the other tests show the refusal without this edit.
* [Area order](ms-lookuprefs-shape/scenario.json) — Excel gives the first cell of the first area and appends subsequent areas in order, including repeated cells and overlapping ranges. Selecting one area with INDEX restores an address that both engines evaluate. [CHOOSE and IF](ms-lookuprefs-switch/scenario.json) switch into and out of the refusal without editing the formula.
* [Lookup](ms-lookuprefs-readers/scenario.json) — changing the key moves the returned address. A miss selects B4 and the address ends in `$B$4,$B$4`. Other CELL properties including contents, row and column agree. [Renaming the sheet](ms-lookuprefs-rename/scenario.json) changes the prefix to `'[book.xlsx]Tax O''Brien'!`. In the [mixed-sheet control](ms-lookuprefs-crossunion/scenario.json) a local fallback puts the two areas on different sheets and both engines give #VALUE! for the address. A match moves both areas back to Data and the refusal returns.

```powershell
cargo xtask scenario --case ms-lookuprefs-crossunion --case ms-lookuprefs-local --case ms-lookuprefs-readers --case ms-lookuprefs-remote --case ms-lookuprefs-rename --case ms-lookuprefs-shape --case ms-lookuprefs-switch --out target/lookup-areas
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 7 workbooks and 46 states. Of 418 formula readings, 350 matched and 0 differed. DNA Calc refused 68 readings. A fresh Excel session reproduced all 46 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-crossunion](ms-lookuprefs-crossunion/scenario.json) | Compare mixed-sheet unions in both orders with a lookup that falls back to a local cell and then returns to Data. | 0 | 4 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-local](ms-lookuprefs-local/scenario.json) | Replace the range with a union of the same two cells, then restore the range. | 0 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-readers](ms-lookuprefs-readers/scenario.json) | Contrast other CELL properties of the same selected area and a two-area union. | 0 | 7 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-remote](ms-lookuprefs-remote/scenario.json) | Replace the range with a union of the same two cells, then restore the range. | 0 | 3 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-rename](ms-lookuprefs-rename/scenario.json) | Rename the lookup sheet and select a different cell. Compare the single address with the union and range. | 0 | 16 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-shape](ms-lookuprefs-shape/scenario.json) | Check touching, overlapping, repeated and ordered areas. Use INDEX to select just one of the remote areas. | 0 | 30 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-lookuprefs-switch](ms-lookuprefs-switch/scenario.json) | Choose between a local union, a remote union and a single remote address. | 0 | 8 |

### CELL after live number format changes

[Microsoft on CELL](https://support.microsoft.com/en-us/excel/functions/cell-function) advises recalculation after changing the number format. [DNA Calc's classifier](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-func/src/format/cell_info.rs#L1-L12) distinguishes format strings saved in files from those assigned through Excel's NumberFormat property. These are live edits on en-ZA Excel with a period decimal separator and a space for grouping. They do not establish how a saved format will reopen or how other locales classify it.

* [Grouped number](ms-cellformat-group/scenario.json) — A1 contains 1234 and F1 is `=CELL("format",A1)`. Both first show G. After assigning `#,##0.00` both still show G at step 1, with DNA Calc reporting AwaitingRecalc. At step 2 ordinary calculation gives Excel `F2` and DNA Calc `,2`. The text difference survives full calculation. Changing to `0.00` and calculating gives `F2` in both.
* [Manual calculation](ms-cellformat-manualgroup/scenario.json) — calculating just the reader gives `F0` versus `,0`. At the next workbook calculation a dependent IF returns 1 versus 0. The comma difference also occurs with scaling commas, a blank read through INDEX, and after copying over an equal value and clearing the destination. Percent and scientific controls agree after calculation.
* [Color](ms-cellformat-negative/scenario.json) — with `[<0][Red]0;0`, calculation gives `F0-` versus `F0` and CELL("color") gives 1 versus 0. A dependent IF returns 10 (`4024000000000000`) versus 20 (`4034000000000000`). Changing the sign and calculating in full leave this difference in place. The [manual variants](ms-cellformat-condition/scenario.json) include reversed token order and unconditional color. Moving red to the second section with `0;[Red]0` restores agreement on calculation.
* [Currency](ms-cellformat-symbol/scenario.json) — `R 0` gives `C0` versus `F0`. Quoting R gives `C0` in both. Escaping R with a backslash gives `F0` versus `C0`.
* **How to read the counts** — 78 verdicts compare different values. The other 57 flag DNA Calc's pending calculation state in automatic mode. Some pending cells still hold a prior difference. In [same format](ms-cellformat-same/scenario.json) and [unrelated blank](ms-cellformat-outside/scenario.json) the values agree throughout. Excel reports calculation complete while DNA Calc reports AwaitingRecalc on CELL formulas or their dependents. A simple addition stays current. Ordinary calculation clears these flags. [Manual control](ms-cellformat-manual/scenario.json) matches throughout.

```powershell
cargo xtask scenario --case ms-cellformat-condition --case ms-cellformat-empty --case ms-cellformat-group --case ms-cellformat-groupcopy --case ms-cellformat-manual --case ms-cellformat-manualgroup --case ms-cellformat-negative --case ms-cellformat-outside --case ms-cellformat-same --case ms-cellformat-scaling --case ms-cellformat-sections --case ms-cellformat-symbol --out target/cell-format
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 12 workbooks and 135 states. Of 377 formula readings, 242 matched and 135 differed. A fresh Excel session reproduced all 135 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-condition](ms-cellformat-condition/scenario.json) | Compare negative, nonpositive and nonnegative thresholds, reversed token order and an unconditional color. | 30 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-empty](ms-cellformat-empty/scenario.json) | Compare a formatted blank with a rectangle and an INDEX reference before and after entry and clearing. | 16 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-group](ms-cellformat-group/scenario.json) | Compare a grouped number and an ungrouped number with two decimal places. | 4 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-groupcopy](ms-cellformat-groupcopy/scenario.json) | Copy the same numeric value over an unformatted cell and then clear its contents. | 18 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-manual](ms-cellformat-manual/scenario.json) | Change format in manual mode, calculate just the readers and then calculate the workbook. | 0 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-manualgroup](ms-cellformat-manualgroup/scenario.json) | In manual mode calculate the direct reader, then all formulas, then return to automatic calculation. | 9 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-negative](ms-cellformat-negative/scenario.json) | Conditionally color negatives in the first section. Change the sign, recalculate fully and move the color to the second section. | 20 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-outside](ms-cellformat-outside/scenario.json) | Format an unrelated blank, then change the input format and calculate just the direct reader. | 4 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-same](ms-cellformat-same/scenario.json) | Assign General to an unchanged cell and then repeat an explicit format. | 6 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-scaling](ms-cellformat-scaling/scenario.json) | Compare scaling commas with a grouping comma and percent. | 9 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-sections](ms-cellformat-sections/scenario.json) | Use colored negative and parenthesized sections. Change the sign without changing the number format. | 11 | 0 |
| [Microsoft / CELL function](https://support.microsoft.com/en-us/excel/functions/cell-function) | [ms-cellformat-symbol](ms-cellformat-symbol/scenario.json) | Compare literal, quoted and escaped currency symbols and an unadorned number. | 8 | 0 |

### Which sheet supplies a calculated database criterion?

[Microsoft on formula criteria](https://support.microsoft.com/en-us/excel/functions/dcounta-function) suggests a relative reference to the first record. The [reference code](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-fml/src/reference/mod.rs#L344-L371) identifies a moving row on another sheet as unmeasured. These four workbooks distinguish the list sheet, the sheet containing the formula criterion and an explicitly named sheet. DNA Calc reports one unsupported reference pattern across 132 readings. All 352 evaluated results match.

* [Minimal case](ms-dbcriteria-minimal/scenario.json) — Data has three sales of 1, 4 and 16. The criterion in H2 is `=Flags!A2=1`. Flags has 0, 1 and 0 in A2:A4. On open Excel returns +0 (`0000000000000000`) for `=DSUM(A1:B4,2,H1:H2)` and DNA Calc refuses F1. Setting Flags!A2 to 1 selects all three sales in Excel. Changing Flags!A3 leaves 21. Fix the row at step 3 with `=Flags!A$2=1` and both return 21, then 0 after an edit. Restore the relative row and the refusal returns through full calculation and rebuild.
* [Criteria on Flags](ms-dbcriteria-local/scenario.json) — Excel gives 4 for `=A2=1` and 0 for `=Flags!A2=1` on open. After the Flags edits these give 4 and 21. The unqualified result follows edits to **Data** instead, changing to 5, 1 and 17 alongside `=Data!A2=1`. The [three-sheet case](ms-dbcriteria-third/scenario.json) separates these results even with the criteria on Grid.
* [Criteria on Data](ms-dbcriteria-remote/scenario.json) — fixing only the column in `Flags!$A2` still produces a refusal. The fixed row and an INDEX over a fixed range evaluate in both engines. INDEX with the record's row selects 4, then 5, then 1 as the flags change. DCOUNTA and DGET also distinguish all records from a single selected record.

```powershell
cargo xtask scenario --case ms-dbcriteria-local --case ms-dbcriteria-minimal --case ms-dbcriteria-remote --case ms-dbcriteria-third --out target/database-criteria
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 4 workbooks and 35 states. Of 484 formula readings, 352 matched and 0 differed. DNA Calc refused 132 readings. A fresh Excel session reproduced all 35 states in 4 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / DCOUNTA function](https://support.microsoft.com/en-us/excel/functions/dcounta-function) | [ms-dbcriteria-local](ms-dbcriteria-local/scenario.json) | Place criteria on the flag sheet. Compare unqualified flags, explicitly qualified flags and a reference back to the list. | 0 | 54 |
| [Microsoft / DCOUNTA function](https://support.microsoft.com/en-us/excel/functions/dcounta-function) | [ms-dbcriteria-minimal](ms-dbcriteria-minimal/scenario.json) | Change a reference to a fixed row, then restore the relative row. Compare the ordinary criterion cell with the selected sum. | 0 | 6 |
| [Microsoft / DCOUNTA function](https://support.microsoft.com/en-us/excel/functions/dcounta-function) | [ms-dbcriteria-remote](ms-dbcriteria-remote/scenario.json) | Place criteria on the list sheet. Compare a relative row on the flag sheet with a fixed row and a lookup indexed by the record. | 0 | 54 |
| [Microsoft / DCOUNTA function](https://support.microsoft.com/en-us/excel/functions/dcounta-function) | [ms-dbcriteria-third](ms-dbcriteria-third/scenario.json) | Put the list, flags and criteria on three sheets. Compare an unqualified row, explicit sheets, a rolling sum and a row number. | 0 | 18 |

### WEEKNUM can return a number after an out-of-range edit

[Microsoft](https://support.microsoft.com/en-us/excel/functions/weeknum-function) lists #NUM! for an out-of-range return type. The [week state handling in DNA Calc](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-func/src/catalogue/dates.rs#L443-L485) suggested varying what ran first. **These are evaluation refusals.** The scenario runner reports an unimplemented WEEKNUM argument when it cannot establish the preceding state. The 46 refused readings describe one limitation. All 100 readings with a result agree.

* [Boundary](ms-weekstate-limit/scenario.json) — `=0*WEEKNUM(A1,A2)+WEEKNUM(A1,A3)` starts with 44928, 2 and 21, giving 1. Change A3 to 22. At step 1 Excel returns 2 (`4000000000000000`) and DNA Calc refuses F1. Change only A2 to 1 and Excel returns 1. Type −1 still gives 1. Both engines return #NUM! for type 0. The [dependent cells](ms-weekstate-chain/scenario.json) also show the change from 2 to 1. Restoring type 2 restores agreement through full calculation and rebuild in all four workbooks.
* [Intervening calls](ms-weekstate-dates/scenario.json) — DATE and DAYS360 preserve the 2 to 1 change. Excel gives #NUM! with EDATE, EOMONTH, YEARFRAC, NETWORKDAYS, WORKDAY or WORKDAY.INTL between the two calls. ISOWEEKNUM gives 2 in both states. These observations apply to the recorded order and Excel build.
* [Branches](ms-weekstate-branches/scenario.json) — at step 1 the final type is 99. Excel gives 2 with EDATE in the unselected IF, IFERROR and CHOOSE arms, but #NUM! with IFS, SWITCH or an unused LET binding. Selecting EDATE changes IF and CHOOSE to #NUM!, then reversing the edit restores 2.

```powershell
cargo xtask scenario --case ms-weekstate-branches --case ms-weekstate-chain --case ms-weekstate-dates --case ms-weekstate-limit --out target/week-state
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 4 workbooks and 30 states. Of 146 formula readings, 100 matched and 0 differed. DNA Calc refused 46 readings. A fresh Excel session reproduced all 30 states in 4 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekstate-branches](ms-weekstate-branches/scenario.json) | Place EDATE in selected and unselected branches and an unused LET binding. Toggle the condition and restore a legal WEEKNUM type. | 0 | 18 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekstate-chain](ms-weekstate-chain/scenario.json) | Split the two calls across dependent cells. Edit the return type alone, then recalculate both cells. | 0 | 3 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekstate-dates](ms-weekstate-dates/scenario.json) | Insert a calendar or business day function between two WEEKNUM calls. Multiply the intervening result by zero. | 0 | 20 |
| [Microsoft / WEEKNUM function](https://support.microsoft.com/en-us/excel/functions/weeknum-function) | [ms-weekstate-limit](ms-weekstate-limit/scenario.json) | Start with ISO weeks, cross from 21 to 22, switch the earlier call from Monday to Sunday, then return to a valid type. | 0 | 5 |

### Formatting a blank changes which subtotals update on AutoFilter

[Microsoft on the last cell](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) explains why formatting a blank can matter to the saved sheet. The following results measure formula values only. The driver does not read UsedRange. See also [SUBTOTAL codes](https://support.microsoft.com/en-us/excel/functions/subtotal-function) and the [stored zero comparison](cw-filterband-short/scenario.json).

* [Minimal pair](ms-filterextent-format/scenario.json) with [G8 control](ms-filterextent-short/scenario.json) — hide row 4 containing D4 = 8. F1 is `=SUBTOTAL(9,D4)+0*H2`. Both engines still give 8 after formatting blank H8. Filter A1:A3 for values below 4. At step 3 Excel gives +0 (`0000000000000000`) and DNA Calc gives 8 (`4020000000000000`). Formatting G8 keeps both at 8. Formatting J8 or assigning General to H8 reproduces the difference. Even a criterion accepting **both** data rows suffices.
* Clearing a typed zero before filtering keeps agreement. Clearing the contents of a formatted blank still gives the difference. A formula returning empty text also suffices. In [clearagain](ms-filterextent-clearagain/scenario.json), clearing a stored zero leaves the first result in place, but after filter removal and full calculation the next filter leaves both at 8.
* [Edges](ms-filterextent-edges/scenario.json) — G2, H2 and H3 give the difference. H1, H4 and I2 keep agreement. It reaches a dependent addition (10 versus 18), ranges extending beyond H and another sheet referring back to Grid!H2. Referring to Out!H2 from Out keeps agreement.
* [All 22 codes](ms-filterextent-all/scenario.json) — with 8 hidden and 12 visible, codes 1–3 and 5–11 diverge at the filter. Excel gives 12 versus 10 for AVERAGE and #DIV/0! versus a number for sample deviation and variance. MAX gives 12 either way. All codes 101–111 agree. The separate AGGREGATE controls and the bare subtotal also agree at the filter.
* Formatting after filtering leaves 8 through ordinary calculation. Reapplying the filter changes Excel to 0. In automatic mode the difference persists through removal and ordinary or targeted calculation, then clears on repeated Hide or full calculation. In [manual mode](ms-filterextent-manual/scenario.json) the difference starts on calculation after filtering and clears on calculation after removal. A full calculation while the filter is still active retains the difference in [clearformat](ms-filterextent-clearformat/scenario.json).

```powershell
cargo xtask scenario --case ms-filterextent-all --case ms-filterextent-allvisible --case ms-filterextent-beyond --case ms-filterextent-clear --case ms-filterextent-clearagain --case ms-filterextent-clearformat --case ms-filterextent-codes --case ms-filterextent-codesplain --case ms-filterextent-cross --case ms-filterextent-edges --case ms-filterextent-empty --case ms-filterextent-format --case ms-filterextent-general --case ms-filterextent-late --case ms-filterextent-manual --case ms-filterextent-repeat --case ms-filterextent-short --out target/filter-extent
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 17 workbooks and 168 states. Of 689 formula readings, 555 matched and 134 differed. A fresh Excel session reproduced all 168 states in 17 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-all](ms-filterextent-all/scenario.json) | Compare all 22 SUBTOTAL codes on one hidden and one visible value, including the single-observation variance errors. | 40 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-allvisible](ms-filterextent-allvisible/scenario.json) | Apply a filter that accepts both rows, then replace it with one that hides a row. | 6 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-beyond](ms-filterextent-beyond/scenario.json) | Format J8 while leaving column H empty. | 4 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-clear](ms-filterextent-clear/scenario.json) | Enter zero in H8, then clear it before filtering. | 0 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-clearagain](ms-filterextent-clearagain/scenario.json) | Clear the previously stored zero, remove the filter and repeat the sequence. | 3 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-clearformat](ms-filterextent-clearformat/scenario.json) | Clear the contents of a formatted blank, filter, calculate in full and reapply. | 5 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-codes](ms-filterextent-codes/scenario.json) | Compare both subtotal groups, counts, AGGREGATE and partially overlapping ranges. | 20 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-codesplain](ms-filterextent-codesplain/scenario.json) | Compare the readers with no formatting change. | 0 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-cross](ms-filterextent-cross/scenario.json) | Compare the same blank reference from another worksheet. | 8 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-edges](ms-filterextent-edges/scenario.json) | Compare the header, both data rows, the first row below and the adjacent column. Include readers of a changed subtotal. | 20 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-empty](ms-filterextent-empty/scenario.json) | Use a formula returning empty text in H8 and reapply after clearing it. | 6 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-format](ms-filterextent-format/scenario.json) | Format blank H8 before applying the filter. | 4 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-general](ms-filterextent-general/scenario.json) | Assign the existing General format to blank H8. | 4 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-late](ms-filterextent-late/scenario.json) | Format blank H8 after filtering and repeat the same filter. | 3 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-manual](ms-filterextent-manual/scenario.json) | In manual mode, calculate after formatting, then after filtering and after removal. | 8 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-repeat](ms-filterextent-repeat/scenario.json) | After removing the filter, calculate the reader and then repeat the hide. | 3 | 0 |
| [Microsoft / Locate and reset the last cell on a worksheet](https://support.microsoft.com/en-us/excel/locate-and-reset-the-last-cell-on-a-worksheet) | [ms-filterextent-short](ms-filterextent-short/scenario.json) | Format G8 before applying the filter. | 0 | 0 |

### An unrelated zero changes how far AutoFilter reaches

[Charles Williams on AutoFilter](https://www.decisionmodels.com/calcsecretsi.htm) describes recalculation of formulas inside the filtered range, including when applying the same criterion again. We asked how far this effect extends outside the list. The tests use the [hidden row from the earlier filter experiments](ms-filterscope-repeat/scenario.json) to make the timing visible.

F1 contains `=SUBTOTAL(9,D4)+0*H2`. D4 holds 8 and H2 is empty. Hide row 4, then filter A1:A3 for amounts below 4. A2 contains 2 and stays visible. A3 contains 4 and drops out. The only difference between the following workbooks is the location of a zero that no formula references.

| Location of zero | Excel F1 after filtering at step 2 | DNA Calc F1 |
|---|---:|---:|
| [G8](cw-filterband-short/scenario.json) | 8 | 8 |
| [H8](cw-filterband-edge/scenario.json) | 0 | 8 |
| [J8](cw-filterband-beyond/scenario.json) | 0 | 8 |

In the [H8 recording](cw-filterband-edge/excel.json), Excel gives zero (`n:0000000000000000`) and DNA Calc gives 8 (`n:4020000000000000`). Removing the filter and calculating leaves Excel at zero until full calculation. In [manual mode](cw-filterband-manual/scenario.json) the difference first appears on calculation at step 4 and disappears on ordinary calculation after filter removal.

- [Extend the sheet during the test](cw-filterband-live/scenario.json). Start with the zero in G8. Both engines give 8 after filtering and after entering another zero in H8. Reapplying the unchanged filter at step 4 changes Excel to zero. DNA Calc stays at 8.
- [Keep the readers on row 1](cw-filterband-rows/scenario.json). References to H2 and H3 give zero in Excel, while H1 and H5 give 8. [A criterion accepting both rows](cw-filterband-all/scenario.json) still produces the difference.
- [Put readers on two sheets](cw-filterband-remote/scenario.json). Both sheets show zero in Excel when the extra reference points to Grid!H2 and 8 when it points to Out!H2. The effect also reaches [through two unchanged formulas](cw-filterband-chain/scenario.json) and [a reference in an unused IF branch](cw-filterband-branch/scenario.json).

```powershell
cargo xtask scenario --case cw-filterband-all --case cw-filterband-beyond --case cw-filterband-branch --case cw-filterband-chain --case cw-filterband-edge --case cw-filterband-live --case cw-filterband-manual --case cw-filterband-remote --case cw-filterband-rows --case cw-filterband-short --out target/filter-band
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 10 workbooks and 84 states. Of 164 formula readings, 122 matched and 42 differed. A fresh Excel session reproduced all 84 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-all](cw-filterband-all/scenario.json) | Apply a criterion that retains every row while H2 stays empty. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-beyond](cw-filterband-beyond/scenario.json) | Move the unrelated zero to J8. Leave column H empty. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-branch](cw-filterband-branch/scenario.json) | Reference H2 only in an unused IF branch. Compare with a literal in the same branch. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-chain](cw-filterband-chain/scenario.json) | Read the empty H2 through two formulas that both stay at zero. Compare the direct subtotal. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-edge](cw-filterband-edge/scenario.json) | Leave H2 empty and move the unrelated zero to H8. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-live](cw-filterband-live/scenario.json) | Start with the zero in G8. Filter once, enter a zero in H8, apply the filter again, and then clear the filter. | 4 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-manual](cw-filterband-manual/scenario.json) | Switch to manual calculation after hiding. Calculate after applying and removing the filter. | 2 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-remote](cw-filterband-remote/scenario.json) | Both sheets read the hidden cell on Grid. Compare references to H2 on the two sheets. | 8 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-rows](cw-filterband-rows/scenario.json) | Place four readers on row 1. Reference a blank in the header row, each data row and a row below the list. | 8 | 0 |
| [Charles Williams / Autofilter](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filterband-short](cw-filterband-short/scenario.json) | Leave H2 empty and put an unrelated zero in G8, one column before H. | 0 | 0 |

### Two subtotals of the same hidden cell can differ by 8 in either direction

[Charles Williams](https://www.decisionmodels.com/calcsecretsi.htm) describes volatility in OFFSET, INDIRECT, SUMIF, IF branches and formulas that depend on volatile cells. We used the [filter outside the subtotal range](ms-filterscope-repeat/scenario.json) to make differences in recalculation visible. The tests record values after each operation. They do not count function calls.

In [the OFFSET case](cw-filtervolatile-offset/scenario.json), D4 holds 8. F1 contains `=SUBTOTAL(9,D4)`, F2 contains `=SUBTOTAL(9,OFFSET(D4,0,0))` and F3 subtracts F2 from F1. The filter covers A1:A3. DNA Calc gives 8, 8 and zero at every step.

| Step | Operation | Excel F1 | Excel F2 | Excel F3 |
|---|---|---:|---:|---:|
| 1 | Hide row 4 | 8 | 8 | 0 |
| 2 | Filter A1:A3 for values below 4 | 8 | 0 | 8 |
| 3 | Calculate | 8 | 0 | 8 |
| 4 | Remove the filter | 8 | 0 | 8 |
| 5 | Calculate | 8 | 8 | 0 |

At step 2 Excel returns zero (`n:0000000000000000`) for F2 and DNA Calc returns 8 (`n:4020000000000000`). Both [the direct reference alone](cw-filtervolatile-direct/scenario.json) and [the INDEX control](cw-filtervolatile-index/scenario.json) agree throughout.

- [Filter before hiding](cw-filtervolatile-reverse/scenario.json) and Excel gives zero for both subtotals. Removing the filter and calculating brings back only the OFFSET result, making F3 **−8** (`n:c020000000000000`). Full calculation restores agreement. [INDIRECT](cw-filtervolatile-indirect/scenario.json) gives both +8 and −8 in one run when full calculation intervenes. [Calculating all three cells together in manual mode](cw-filtervolatile-manual/scenario.json) keeps their difference at zero.
- Three pairs add zero to the same direct subtotal. Excel gives **0 and 8** at step 2 in each pair. Compare [TODAY in an unused branch with a reference to a volatile cell there](cw-filtervolatile-branch/scenario.json), [INDEX selecting a volatile or constant zero](cw-filtervolatile-selected/scenario.json) and [a short or full SUMIF sum range](cw-filtervolatile-sumif/scenario.json). DNA Calc gives 8 for both members. The recorded values are independent of the date.
- [An identical edit also separates two readers](cw-filtervolatile-dirty/scenario.json). After filtering, entering 1 in K8 leaves both at 8. At step 4 entering 1 over 1 in H8 changes only the Excel subtotal with `+0*H8` to zero. After removing the filter, another identical H8 entry brings it back to 8.

```powershell
cargo xtask scenario --case cw-filtervolatile-branch --case cw-filtervolatile-direct --case cw-filtervolatile-dirty --case cw-filtervolatile-index --case cw-filtervolatile-indirect --case cw-filtervolatile-manual --case cw-filtervolatile-offset --case cw-filtervolatile-reverse --case cw-filtervolatile-selected --case cw-filtervolatile-sumif --out target/filter-volatile
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 10 workbooks and 84 states. Of 252 formula readings, 202 matched and 50 differed. A fresh Excel session reproduced all 84 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Volatile Functions and IF](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-branch](cw-filtervolatile-branch/scenario.json) | Compare TODAY in an unused branch with an unused reference to a volatile cell. | 6 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-direct](cw-filtervolatile-direct/scenario.json) | Remove OFFSET and its dependent while leaving all operations in place. | 0 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-dirty](cw-filtervolatile-dirty/scenario.json) | Re-enter the same value in a zero-weighted precedent after an unrelated edit. Repeat after clearing the filter. | 6 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-index](cw-filtervolatile-index/scenario.json) | Replace OFFSET with INDEX pointing to D4. Keep the subtraction. | 0 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-indirect](cw-filtervolatile-indirect/scenario.json) | Compare a direct reference with INDIRECT. Issue a full calculation before removing the filter. | 8 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-manual](cw-filtervolatile-manual/scenario.json) | Hide first in automatic mode and then switch to manual. Calculate both readers and the difference together. | 4 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-offset](cw-filtervolatile-offset/scenario.json) | Hide row 4 and filter rows 1 to 3. Read D4 directly and through OFFSET, then subtract the results. | 6 | 0 |
| [Charles Williams / Volatile Functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-reverse](cw-filtervolatile-reverse/scenario.json) | Filter before hiding the row. Calculate after removing the filter while D4 remains hidden. | 8 | 0 |
| [Charles Williams / Dependents of Volatile functions](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-selected](cw-filtervolatile-selected/scenario.json) | Add zero through INDEX. Select either the volatile zero or a constant zero outside the filtered rows. | 6 | 0 |
| [Charles Williams / Volatile Functions and SUMIF](https://www.decisionmodels.com/calcsecretsi.htm) | [cw-filtervolatile-sumif](cw-filtervolatile-sumif/scenario.json) | Add zero from SUMIF with two different sum range lengths. Keep all arguments away from the filtered rows. | 6 | 0 |

### Hiding an already hidden row switches a subtotal twice

[Microsoft's SUBTOTAL reference](https://support.microsoft.com/en-us/excel/functions/subtotal-function) distinguishes manually hidden rows from filtered rows. The [earlier table case](ms-filterresize-hide/scenario.json) suggested testing whether a filter on a separate range affects that distinction. In the [smallest example](ms-filterscope-repeat/scenario.json), D4 contains 8 and F1 contains `=SUBTOTAL(9,D4)`. The filter covers only A1:A3. The [Excel driver](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/tools/excel-session/scenario-job.ps1#L223-L234) sets the entire row's Hidden property on every hide call.

| Step | Operation | Excel F1 | DNA Calc F1 |
|---|---|---:|---:|
| 1 | Hide row 4 | 8 | 8 |
| 2 | Filter A1:A3 for values below 4 | 8 | 8 |
| 3 | Hide row 4 again | 0 | 8 |
| 4 | Remove the filter | 0 | 8 |
| 5 | Hide row 4 a third time | 8 | 8 |

The first difference at step 3 is `n:0000000000000000` versus `n:4020000000000000`. No step shows the row. [Three hides without a filter](ms-filterscope-none/scenario.json) leave 8 in both engines.

- **Which calculation matters?** After hiding first and then filtering, [calculating F1 directly](ms-filterscope-range/scenario.json) leaves 8. [Calculating the sheet](ms-filterscope-sheet/scenario.json) also leaves 8. Full calculation changes Excel to zero. After removing the filter, sheet calculation leaves zero and full calculation restores 8. [Filtering a table](ms-filterscope-table/scenario.json) also separates range from full calculation. In [manual mode](ms-filterscope-manual/scenario.json), filtering first and then hiding makes the next calculation of F1 return zero in Excel.
- **Must any row fail the filter?** [A criterion accepting every record](ms-filterscope-all/scenario.json) still produces zero in Excel when row 4 is then hidden. Both engines give 8 for `AGGREGATE(9,0,D4)` and zero for `AGGREGATE(9,1,D4)` and `SUBTOTAL(109,D4)`. See [Microsoft's AGGREGATE options](https://support.microsoft.com/en-us/excel/functions/aggregate-function).
- **Which sheet matters?** [Filter Grid and hide row 4 on both sheets](ms-filterscope-cross/scenario.json). In Excel, readers on either sheet give zero for Grid!D4 and 8 for Out!D4. DNA Calc gives 8 for both. [Rows above and far below the filter](ms-filterscope-distant/scenario.json) show the same effect on Grid. Removing the filter followed by full calculation restores agreement.

```powershell
cargo xtask scenario --case ms-filterscope-all --case ms-filterscope-cross --case ms-filterscope-distant --case ms-filterscope-manual --case ms-filterscope-none --case ms-filterscope-range --case ms-filterscope-repeat --case ms-filterscope-sheet --case ms-filterscope-table --out target/filter-scope
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 9 workbooks and 83 states. Of 187 formula readings, 159 matched and 28 differed. A fresh Excel session reproduced all 83 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-all](ms-filterscope-all/scenario.json) | Apply a criterion that accepts every row. Compare SUBTOTAL and AGGREGATE over the hidden cell before and after clearing the filter. | 4 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-cross](ms-filterscope-cross/scenario.json) | Filter Grid and hide row 4 first on Out and then on Grid. Each sheet reads both cells. | 6 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-distant](ms-filterscope-distant/scenario.json) | Hide one row above the filtered list and another far below it. Clear the filter while both stay hidden. | 7 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-manual](ms-filterscope-manual/scenario.json) | Use manual calculation. Remove the filter and calculate, then repeat the hide and calculate once more. | 5 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-none](ms-filterscope-none/scenario.json) | Repeat the same three hides without filtering. | 0 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-range](ms-filterscope-range/scenario.json) | Calculate just the subtotal while the filter is active and once more after removing it. | 0 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-repeat](ms-filterscope-repeat/scenario.json) | Hide row 4 before filtering rows 1 to 3. Repeat the same hide after applying the filter and again after removing it. | 2 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-sheet](ms-filterscope-sheet/scenario.json) | Calculate the sheet while the filter is active and again after removing it. Compare full calculation. | 3 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterscope-table](ms-filterscope-table/scenario.json) | Filter a table after hiding a row outside it. Calculate the subtotal alone and then the workbook in full. | 1 | 0 |

### Resizing a filtered table and hiding a row below it

[Microsoft](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) says applying a filter again can change the result after edits or recalculation. We asked whether resizing Stock has the same effect. [DNA Calc checks the criteria when the filter area changes](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/tables.rs#L2068-L2089). In these tests a repeated filter step sends the same criterion to the current table range. It uses [Range.AutoFilter](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/tools/excel-session/scenario-job.ps1#L229-L232) in Excel and [TableFilter](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/tools/workbook-cases/src/scenario/edits.rs#L364-L382) in DNA Calc.

- **Grow.** [Filter 2 and 4 for values below 4](ms-filterresize-grow/scenario.json), then extend Stock over 8 at step 2. Excel gives 10 (`n:4024000000000000`) for `SUBTOTAL(9,Stock[Amount])`. DNA Calc gives 2 (`n:4000000000000000`). Full calculation preserves the difference. Issuing the criterion again gives 2 in both. [Adding 1 instead](ms-filterresize-pass/scenario.json) agrees throughout.
- **Change an existing row.** Change the filtered 4 to 3 [directly](ms-filterresize-edit/scenario.json) or [through a formula](ms-filterresize-formula/scenario.json), then extend Stock over 1. Excel includes 2 and 1. DNA Calc also includes 3. [Resizing to the same area](ms-filterresize-stay/scenario.json) leaves 3 excluded in both until the next filter step.
- **Shrink.** [Remove the filtered 8 from Stock](ms-filterresize-shrink/scenario.json) while keeping the worksheet cells. Column D holds the same numbers outside the table. Both subtotals over D2:D4 stay at 2 in Excel even after calculating their cells directly. DNA Calc gives 10. Full calculation brings Excel to 10. [Removing a visible row](ms-filterresize-visible/scenario.json) agrees throughout. [Growing back immediately](ms-filterresize-regrow/scenario.json) gives Excel 10 inside Stock and 2 in column D until full calculation. DNA Calc gives 2 for both until the criterion is issued again, when both engines agree on 2.
- **Hide outside the table.** [Microsoft describes how SUBTOTAL treats hidden rows](https://support.microsoft.com/en-us/excel/functions/subtotal-function). [With Stock filtered](ms-filterresize-hide/scenario.json), hide row 4 just below it. Excel gives zero (`n:0000000000000000`) for `SUBTOTAL(9,D4)`. DNA Calc gives 8 (`n:4020000000000000`). Code 109 gives zero in both. Showing the row restores agreement. [Without the filter](ms-filterresize-nofilter/scenario.json), both engines include the hidden 8 with code 9.

```powershell
cargo xtask scenario --case ms-filterresize-edit --case ms-filterresize-formula --case ms-filterresize-grow --case ms-filterresize-hide --case ms-filterresize-nofilter --case ms-filterresize-pass --case ms-filterresize-regrow --case ms-filterresize-shrink --case ms-filterresize-stay --case ms-filterresize-visible --out target/filter-resize
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 10 workbooks and 84 states. Of 204 formula readings, 173 matched and 31 differed. A fresh Excel session reproduced all 84 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-edit](ms-filterresize-edit/scenario.json) | Change a filtered 4 to 3. Extend Stock over a matching value and reissue the filter. | 2 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-formula](ms-filterresize-formula/scenario.json) | Let a formula in the filtered row change from 4 to 3. Calculate before extending Stock. | 2 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-grow](ms-filterresize-grow/scenario.json) | Extend Stock over an 8 that fails the current filter. Calculate before issuing the filter again. | 3 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterresize-hide](ms-filterresize-hide/scenario.json) | Filter Stock, then hide the row below it by hand. Read that row alone and as part of a longer range. | 6 | 0 |
| [Microsoft / SUBTOTAL function](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-filterresize-nofilter](ms-filterresize-nofilter/scenario.json) | Hide the row below Stock without filtering. Use the same four readers. | 0 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-pass](ms-filterresize-pass/scenario.json) | Change only the new amount from 8 to 1 so it meets the criterion. | 0 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-regrow](ms-filterresize-regrow/scenario.json) | Remove the last filtered row and restore it. Compare the table and outside subtotals after range and full calculation. | 12 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-shrink](ms-filterresize-shrink/scenario.json) | Drop a filtered row from Stock. Recalculate the two subtotals outside the table before applying the criterion again. | 6 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-stay](ms-filterresize-stay/scenario.json) | Change a filtered 4 to 3. Resize to the original area and reissue the filter. | 0 | 0 |
| [Microsoft / Reapply a filter and sort, or clear a filter](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) | [ms-filterresize-visible](ms-filterresize-visible/scenario.json) | Repeat the shrink with a matching last row. | 0 | 0 |

### A quoted colon changes which cell a formula reads after a table grows

Two implementation details suggested these tests. DNA Calc [checks the formula for a colon before rewriting references](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) and [skips existing legacy arrays when collecting formulas](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/tables.rs#L484-L527). The Excel results below come from resizing Stock in the saved workbooks.

- In the [one-formula case](other-tablereach-colon/scenario.json), A2 contains 10 and A3 contains 20. At step 1 grow Stock from A1:A2 to A1:A3. Excel keeps `=A2+LEN(":")` and returns 11 (`n:4026000000000000`). DNA Calc changes A2 to A3 and returns 21 (`n:4035000000000000`). The difference survives rebuild. [Changing the quoted colon to a comma](other-tablereach-comma/scenario.json) gives agreement throughout.
- [Put 10 in both rows](other-tablereach-equal/scenario.json) and the first result matches bit for bit. FORMULATEXT already shows the different references. Changing A2 to 15 gives 16 in Excel and 11 in DNA Calc.
- A colon in [an unrelated range](other-tablereach-elsewhere/scenario.json) also moves the reference. Shrinking Stock back leaves it pointing outside the table. [Starting with two data rows](other-tablereach-two/scenario.json) prevents the difference. [Entering a number in the blank row below Stock](other-tablereach-absolute/scenario.json) even moves `$A$2` to `$A$3` in DNA Calc. In [a formula with both forms](other-tablereach-degenerate/scenario.json), both engines extend `A2:A2` to `A2:A3`. Only DNA Calc moves the separate A2 as well.
- **Legacy array formulas.** Grow Stock from A1:A4 to A1:A5. Both engines extend [an ordinary SUM](other-tablereach-ordinary/scenario.json) through A5. For [the same SUM entered as a legacy array](other-tablereach-legacy/scenario.json), Excel extends the range and returns 150 (`n:4062c00000000000`). DNA Calc retains A2:A4 and returns 70 (`n:4051800000000000`). Changing A5 to 90 gives 160 versus 70 through rebuild.

There were 25 formula text differences in addition to the value comparisons below. Neither engine refused an edit in this set.

```powershell
cargo xtask scenario --case other-tablereach-absolute --case other-tablereach-colon --case other-tablereach-comma --case other-tablereach-degenerate --case other-tablereach-elsewhere --case other-tablereach-equal --case other-tablereach-legacy --case other-tablereach-ordinary --case other-tablereach-two --out target/table-reach
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 9 workbooks and 46 states. Of 122 formula readings, 76 matched and 46 differed. A fresh Excel session reproduced all 46 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-absolute](other-tablereach-absolute/scenario.json) | Fix both coordinates of the single cell. Grow Stock by entering a number below it. | 8 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-colon](other-tablereach-colon/scenario.json) | Grow a one-row table under a single-cell reference. The only colon is inside a text literal. | 3 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-comma](other-tablereach-comma/scenario.json) | Change only the quoted character from a colon to a comma. | 0 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-degenerate](other-tablereach-degenerate/scenario.json) | Use A2:A2 as a range alongside the single-cell reference. | 10 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-elsewhere](other-tablereach-elsewhere/scenario.json) | Put the colon in an unrelated range. Change the first data cell after resizing. | 10 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-equal](other-tablereach-equal/scenario.json) | Expand over another 10. Read the formula text before changing A2 to 15. | 7 | 0 |
| [DNA Calc / Selecting formulas to update after a table resize](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/tables.rs#L484-L527) | [other-tablereach-legacy](other-tablereach-legacy/scenario.json) | Resize Stock with a single-cell legacy array formula. | 8 | 0 |
| [DNA Calc / Selecting formulas to update after a table resize](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/tables.rs#L484-L527) | [other-tablereach-ordinary](other-tablereach-ordinary/scenario.json) | Use the same sum as an ordinary formula and change the new last row. | 0 | 0 |
| [DNA Calc / Rewriting a reference as a table changes size](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-engine/src/structural.rs#L530-L560) | [other-tablereach-two](other-tablereach-two/scenario.json) | Start with two data rows. The formula still reads A2 and a separate range. | 0 | 0 |

### When an entry below a table becomes data or a total

Microsoft describes [automatic expansion into empty rows](https://learn.microsoft.com/en-us/office/vba/api/excel.autocorrect.autoexpandlistrange) and explains why [a column sum excludes the total row](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables). We tested two questions beyond those descriptions. Can writing an unchanged value add a row? Can a formula with no reference to the table become a total?

These cases use the scenario [`type` step](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/tools/workbook-cases/src/scenario.rs#L1640-L1653). It assigns [Range.Formula](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/tools/excel-session/scenario-job.ps1#L216) in Excel and sends a program entry to DNA Calc. The observations concern that operation. We did not simulate keyboard input or change Excel's automatic expansion settings. DNA Calc checks [whether the destination was blank](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/session.rs#L2603-L2617) and [whether a formula refers to the table](https://github.com/DnaCalc/DnaCalc/blob/bf57e85cd918e511c6710c9ae37825e2f2b910bd/crates/calc-host/src/tables.rs#L2208-L2226). Those checks suggested the controls.

- **Same value, new membership.** Stock has one data cell, A2 with 10. [Write 20 over 20 in A3](ms-tableentry-same/scenario.json). At step 1 Excel counts two data rows and sums 30 (`n:403e000000000000`). DNA Calc counts one and sums 10 (`n:4024000000000000`). Explicitly resizing Stock to A1:A3 restores agreement. Both grow when [A3 starts blank](ms-tableentry-empty/scenario.json) and neither grows [across a gap](ms-tableentry-gap/scenario.json). In [manual mode](ms-tableentry-manual/scenario.json) the row counts diverge when D1 alone is calculated. The sums still agree until ordinary calculation.
- **Same number, different row.** With A3 blank, [enter 11](ms-tableentry-number/scenario.json) and both engines sum 21. [Enter `=10+1`](ms-tableentry-constant/scenario.json) instead. Both report three rows for `Stock[#All]`. Excel reads 11 from the totals row and sums 10 over the data. DNA Calc counts two data rows and sums 21 (`n:4035000000000000`). The [single-reader case](ms-tableentry-bare/scenario.json) retains the difference through rebuild.
- [Referencing A2](ms-tableentry-inside/scenario.json) gives a total in both engines. [Referencing H1](ms-tableentry-outside/scenario.json) gives a total only in Excel. Changing H1 to 40 gives data sums of 10 and 51. [Entering another number underneath](ms-tableentry-newrow/scenario.json) leaves one data row in Excel and gives three in DNA Calc.

```powershell
cargo xtask scenario --case ms-tableentry-bare --case ms-tableentry-constant --case ms-tableentry-empty --case ms-tableentry-gap --case ms-tableentry-inside --case ms-tableentry-manual --case ms-tableentry-newrow --case ms-tableentry-number --case ms-tableentry-outside --case ms-tableentry-same --out target/table-entry
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 10 workbooks and 55 states. Of 178 formula readings, 119 matched and 59 differed. A fresh Excel session reproduced all 55 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-bare](ms-tableentry-bare/scenario.json) | Enter a constant expression under Stock and observe only the data sum. | 3 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-constant](ms-tableentry-constant/scenario.json) | Enter a constant expression below Stock. | 12 | 0 |
| [Microsoft / AutoCorrect.AutoExpandListRange property](https://learn.microsoft.com/en-us/office/vba/api/excel.autocorrect.autoexpandlistrange) | [ms-tableentry-empty](ms-tableentry-empty/scenario.json) | Enter the same number in a blank cell directly below Stock, then explicitly include that row. | 0 | 0 |
| [Microsoft / AutoCorrect.AutoExpandListRange property](https://learn.microsoft.com/en-us/office/vba/api/excel.autocorrect.autoexpandlistrange) | [ms-tableentry-gap](ms-tableentry-gap/scenario.json) | Write the existing number back one row farther down. | 0 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-inside](ms-tableentry-inside/scenario.json) | Enter a formula below Stock referring to a cell inside the table. Change that cell. | 0 | 0 |
| [Microsoft / AutoCorrect.AutoExpandListRange property](https://learn.microsoft.com/en-us/office/vba/api/excel.autocorrect.autoexpandlistrange) | [ms-tableentry-manual](ms-tableentry-manual/scenario.json) | Repeat the existing number in manual mode. Calculate the data row count before the sum. | 9 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-newrow](ms-tableentry-newrow/scenario.json) | Enter the same formula below Stock and then another number below the result. | 19 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-number](ms-tableentry-number/scenario.json) | Enter the number 11 in place of the expression that evaluates to 11. | 0 | 0 |
| [Microsoft / Using structured references with Excel tables](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) | [ms-tableentry-outside](ms-tableentry-outside/scenario.json) | Enter a formula below Stock referring to a cell outside the table. Change that cell. | 12 | 0 |
| [Microsoft / AutoCorrect.AutoExpandListRange property](https://learn.microsoft.com/en-us/office/vba/api/excel.autocorrect.autoexpandlistrange) | [ms-tableentry-same](ms-tableentry-same/scenario.json) | Write the existing number back directly below Stock, then explicitly include that row. | 4 | 0 |

### Writing into the last row of a spill before a pending shrink

[Microsoft](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) describes how structured references track table rows and how an occupied cell can block a spill. These experiments ask which cells still count as part of the spill under manual calculation.

- In the [minimal case](ms-stockresize-minimal/scenario.json), D1 contains `=SEQUENCE(A1)` and A1 is 2. Switch to manual, change A1 to 1 and write 99 into D2. Both still showed the two original rows before that last edit. At step 3 Excel immediately shows `#SPILL!` (`e:2045`) in D1. DNA Calc gives 1 (`n:3ff0000000000000`). Ordinary calculation restores agreement with 99 still in D2.
- [Shrinking Stock](ms-stockresize-shrink/scenario.json) from two data rows to one gives the same result with `=Stock[Cost]` away from the table. Calculating only `=SUM(D1#)` gives the error in Excel and 10 in DNA Calc. [Calculating D1 before the write](ms-stockresize-refresh/scenario.json) restores agreement. [Keeping both rows](ms-stockresize-steady/scenario.json) gives the error in both engines.
- [Shrinking from three rows to two](ms-stockresize-tail/scenario.json) and writing in D3 also empties D2 in Excel. Calculate just the readers at step 4. Excel gives `#SPILL!` for the spill sum and zero (`n:0000000000000000`) for `=D2`. DNA Calc gives 3 and 2. [Writing in D2 instead](ms-stockresize-inside/scenario.json) blocks both spills and all readings agree.
- [Clearing the new value](ms-stockresize-clear/scenario.json) before calculating leaves the error in Excel. The spill total still reads it until ordinary calculation. No edits were refused.

```powershell
cargo xtask scenario --case ms-stockresize-clear --case ms-stockresize-inside --case ms-stockresize-minimal --case ms-stockresize-refresh --case ms-stockresize-shrink --case ms-stockresize-steady --case ms-stockresize-tail --out target/stock-resize
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `bf57e85cd918` were compared across 7 workbooks and 65 states. Of 140 formula readings, 128 matched and 12 differed. A fresh Excel session reproduced all 65 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-clear](ms-stockresize-clear/scenario.json) | Clear the new value before calculating anything. Calculate the spill total while the anchor still shows its earlier result. | 4 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-inside](ms-stockresize-inside/scenario.json) | After the same shrink, write into the second row instead. That cell belongs to both the old and new output. | 0 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-minimal](ms-stockresize-minimal/scenario.json) | Request one row in place of two and write into the last displayed child before calculating. Observe only the array. | 1 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-refresh](ms-stockresize-refresh/scenario.json) | Calculate the anchor after shrinking Stock and before writing into the former child. | 0 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-shrink](ms-stockresize-shrink/scenario.json) | Shrink Stock from two data rows to one in manual mode. Write into the last displayed child and calculate the spill total first. | 3 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-steady](ms-stockresize-steady/scenario.json) | Keep both rows in Stock and write into the child. Clear the obstruction after calculating. | 0 | 0 |
| [Microsoft / Dynamic array formulas and spilled array behavior](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-and-spilled-array-behavior) | [ms-stockresize-tail](ms-stockresize-tail/scenario.json) | Shrink from three rows to two. Write into the third row and read the spill total and the surviving middle cell separately. | 4 | 0 |

### A blank table cell blocks a spill from outside the table

[Microsoft's guidance on #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) covers a formula inside an Excel table. In these tests the formula is always outside. The [DNA Calc check for tables](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-engine/src/spill.rs#L270-L275) checks whether the table contains the anchor.

- [Expand](ms-tablespill-expand/scenario.json) opens with `=SEQUENCE(1,3)` in A3 spilling through C3, one row below Stock. At step 1 extend the table from C1:C2 to C1:C3. Excel returns `#SPILL!` (`e:2045`) in A3. C3 is blank and the table sum stays 10 (`n:4024000000000000`). DNA Calc keeps the spill, so C3 holds 3 and the table sum becomes 13 (`n:402a000000000000`). Full calculation and rebuild preserve the difference.
- [Release](ms-tablespill-release/scenario.json) starts with the overlap. Shrinking the table restores the spill immediately in automatic mode. In [manual mode](ms-tablespill-manual/scenario.json), Excel waits for ordinary calculation.
- Widening the spill into a blank table cell also shows the difference. Narrowing it restores agreement. The same width changes [below the table](ms-tablespill-below/scenario.json) agree throughout.
- Clearing 99 from C3 while it belongs to Stock releases the spill only in DNA Calc. Shrinking Stock first leaves 99 blocking both engines until it is cleared.

```powershell
cargo xtask scenario --case ms-tablespill-below --case ms-tablespill-clear --case ms-tablespill-expand --case ms-tablespill-literal --case ms-tablespill-manual --case ms-tablespill-release --case ms-tablespill-width --out target/table-spill
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `dfef5e0be682` were compared across 7 workbooks and 38 states. Of 152 formula readings, 108 matched and 44 differed. A fresh Excel session reproduced all 38 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-below](ms-tablespill-below/scenario.json) | Repeat the width changes on the first row below the table. | 0 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-clear](ms-tablespill-clear/scenario.json) | Clear the last table value before shrinking the table. | 4 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-expand](ms-tablespill-expand/scenario.json) | Extend the table over the last cell of a working spill. Keep the overlap through rebuild. | 16 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-literal](ms-tablespill-literal/scenario.json) | Shrink the table before clearing the same value. | 0 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-manual](ms-tablespill-manual/scenario.json) | Shrink the table in manual mode, then request ordinary calculation. | 12 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-release](ms-tablespill-release/scenario.json) | Start with a blank table cell at the end of the intended spill. Remove the last table row. | 4 | 0 |
| [Table formula and #SPILL!](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) | [ms-tablespill-width](ms-tablespill-width/scenario.json) | Widen the spill by one column into a blank table cell, then narrow it. | 8 | 0 |

### Changing a name can change the text of a formula that uses it

[Mynda Treacy's INDEX examples](https://www.myonlinetraininghub.com/5-excel-index-function-secrets) use numbered areas in the order supplied. That prompted a comparison of two adjacent areas with one range covering the same cells. We tested how [implicit intersection](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/eval/refops.rs#L168-L186) and [INDIRECT](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/reference/text.rs#L1063-L1084) respond to changing the definition of `Pieces`, initially `Grid!$A$1:$A$2`.

- In [union](other-areaorder-union/scenario.json), step 1 changes the name to two areas, A1:A2 and A3:A4. D1 gives `#VALUE!` in both engines. Excel's `FORMULATEXT(D1)` keeps `=@Pieces` while DNA Calc returns `=Pieces`. The worksheet's length calculation gives 8 (`n:4020000000000000`) versus 7 (`n:401c000000000000`). Full calculation leaves this difference intact. Entering the formula after creating the union reproduces it.
- [Narrowing the name to A1](other-areaorder-one/scenario.json) produces the same text difference even though D1 stays 1. Extending the name to A1:A4 as one area keeps both engines in agreement.
- [Parenthesizing the original two-cell reference](other-areaorder-paren/scenario.json) leaves `AREAS(Pieces)` at 1 and `SUM(Pieces)` at 3. Excel's `SUM(INDIRECT("Pieces"))` changes from 3 to `#REF!` (`e:2023`). DNA Calc refuses that evaluation. Defining two adjacent areas gives the same refusal, while the single four-cell range works. Editing A2 still updates the direct sum.

Restoring the original name restores agreement in every case. The four refusals below count two observations in each of two workbooks.

```powershell
cargo xtask scenario --case other-areaorder-fresh --case other-areaorder-long --case other-areaorder-one --case other-areaorder-paren --case other-areaorder-two --case other-areaorder-union --case other-areaorder-whole --out target/area-order
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `dfef5e0be682` were compared across 7 workbooks and 43 states. Of 152 formula readings, 136 matched and 12 differed. DNA Calc refused 4 readings. A fresh Excel session reproduced all 43 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Implicit intersection of a name](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/eval/refops.rs#L168-L186) | [other-areaorder-fresh](other-areaorder-fresh/scenario.json) | Enter the intersection after defining the union. | 4 | 0 |
| [DNA Calc / Implicit intersection of a name](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/eval/refops.rs#L168-L186) | [other-areaorder-long](other-areaorder-long/scenario.json) | Extend the name to the same four cells in a single area. | 0 | 0 |
| [DNA Calc / Implicit intersection of a name](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/eval/refops.rs#L168-L186) | [other-areaorder-one](other-areaorder-one/scenario.json) | Narrow the name to one cell and restore it. | 4 | 0 |
| [DNA Calc / INDIRECT and defined names](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/reference/text.rs#L1063-L1084) | [other-areaorder-paren](other-areaorder-paren/scenario.json) | Wrap the original reference in parentheses. Read the name directly and through INDIRECT. | 0 | 2 |
| [DNA Calc / INDIRECT and defined names](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/reference/text.rs#L1063-L1084) | [other-areaorder-two](other-areaorder-two/scenario.json) | Define the name as two adjacent areas. Read it directly and through INDIRECT. | 0 | 2 |
| [DNA Calc / Implicit intersection of a name](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/eval/refops.rs#L168-L186) | [other-areaorder-union](other-areaorder-union/scenario.json) | Expand a name from a single area to two adjacent areas. Check the explicit intersection and its formula text. | 4 | 0 |
| [DNA Calc / INDIRECT and defined names](https://github.com/DnaCalc/DnaCalc/blob/dfef5e0be682790ef339c3eba13520f7c68550e8/crates/calc-fml/src/reference/text.rs#L1063-L1084) | [other-areaorder-whole](other-areaorder-whole/scenario.json) | Extend the name as a single area. Read it directly and through INDIRECT. | 0 | 0 |

### Setting displayed precision again can recalculate a spill

[Microsoft](https://support.microsoft.com/en-us/excel/set-rounding-precision) describes how displayed precision affects numbers. These experiments ask when a new format takes effect. With A1 set to 3, B1 spills `=SEQUENCE(2)/A1`. We enable precision as displayed and give B2 the format `0.00`. D1 reads B2 and D2 sums `B1#`.

- In the [control](ms-showspill-child/scenario.json), both engines keep B2 at `n:3fe5555555555558` (about 0.666667) through ordinary calculation. Full calculation gives 0.67 (`n:3fe570a3d70a3d71`).
- [Set the same option again](ms-showspill-again/scenario.json) at step 3 and Excel immediately gives 0.67. DNA Calc keeps the earlier value. The Excel driver assigns `PrecisionAsDisplayed = $true` each time. [DNA Calc returns early](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-host/src/session.rs#L2866-L2869) when already enabled.
- [Assign General to B1](ms-showspill-general/scenario.json), its existing format, and the result reverses. Excel keeps the earlier value and DNA Calc gives 0.67. Both differences survive ordinary calculation and disappear on full calculation. Changing B1 to `0.0` instead updates B2 immediately in both engines.
- With [INDIRECT](ms-showspill-volatile/scenario.json) reading A1, Excel gives 0.67 at step 2 as soon as B2 is formatted. DNA Calc reports pending recalculation and keeps the earlier value until ordinary calculation.

All five differing states also affect D1 and D2. The runner counts B1 as a mismatch in each because its spill differs or calculation is pending. B1's own numeric bits agree.

```powershell
cargo xtask scenario --case ms-showspill-again --case ms-showspill-change --case ms-showspill-child --case ms-showspill-general --case ms-showspill-volatile --out target/show-spill
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `35fcccdf919f` were compared across 5 workbooks and 33 states. Of 99 formula readings, 84 matched and 15 differed. A fresh Excel session reproduced all 33 states in 5 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Set rounding precision](https://support.microsoft.com/en-us/excel/set-rounding-precision) | [ms-showspill-again](ms-showspill-again/scenario.json) | Enable precision as displayed again after formatting only the second spill cell. | 6 | 0 |
| [Microsoft / Set rounding precision](https://support.microsoft.com/en-us/excel/set-rounding-precision) | [ms-showspill-change](ms-showspill-change/scenario.json) | Change the anchor from General to one decimal place after formatting the spill child. | 0 | 0 |
| [Microsoft / Set rounding precision](https://support.microsoft.com/en-us/excel/set-rounding-precision) | [ms-showspill-child](ms-showspill-child/scenario.json) | Format only the second cell of a spill after enabling precision as displayed. Compare ordinary and full calculation. | 0 | 0 |
| [Microsoft / Set rounding precision](https://support.microsoft.com/en-us/excel/set-rounding-precision) | [ms-showspill-general](ms-showspill-general/scenario.json) | Assign General to the anchor, which already uses General, after formatting only the spill child. | 6 | 0 |
| [Microsoft / Set rounding precision](https://support.microsoft.com/en-us/excel/set-rounding-precision) | [ms-showspill-volatile](ms-showspill-volatile/scenario.json) | Use INDIRECT to read the same divisor. Change the format of only the spill child. | 3 | 0 |

### Two formulas that Excel reports as identical can fill differently

The [DNA Calc reference rules](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-fml/src/reference/transform.rs#L1374-L1388) distinguish a copy from a sort at the sheet edge. We tried filling from an explicit range that spans every row or column. Both engines agree on the filled values. The difference appears in worksheet formulas that read the source text.

- In [reenter](other-copyedge-reenter/scenario.json), step 1 assigns `=ROWS(A1:A1048576)` to C3. Both engines return 1,048,576. Excel's `FORMULATEXT(C3)` gives `=ROWS(A:A)` and its length is 10 (`n:4024000000000000`). DNA Calc keeps the explicit endpoints and returns length 18 (`n:4032000000000000`). Filling down gives `#REF!` in both engines.
- At step 3, enter exactly the shorthand Excel just reported. Both text readers now agree. Filling down gives 1,048,576. Restoring the original input reproduces the difference and the next fill gives `#REF!` again. The text difference survives full calculation and rebuild.
- In [opened](other-copyedge-opened/scenario.json), Excel saves the original explicit input as `ROWS(A:A)` in the worksheet XML. After reopening, both engines fill down successfully. Fixing only the last row also gives agreement, with 1,048,575 rows in the filled range.
- The same distinction applies across a row. Excel reports `=COLUMNS(1:1)` with length 13, while DNA Calc reports `=COLUMNS(A1:XFD1)` with length 17.

```powershell
cargo xtask scenario --case other-copyedge-fixed --case other-copyedge-opened --case other-copyedge-reenter --case other-copyedge-width --out target/copy-edge
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `35fcccdf919f` were compared across 4 workbooks and 23 states. Of 82 formula readings, 62 matched and 20 differed. A fresh Excel session reproduced all 23 states in 4 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Relative references in copies and sorts](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-fml/src/reference/transform.rs#L1374-L1388) | [other-copyedge-fixed](other-copyedge-fixed/scenario.json) | Anchor only the last row. Check the text and row count after filling down. | 0 | 0 |
| [DNA Calc / Relative references in copies and sorts](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-fml/src/reference/transform.rs#L1374-L1388) | [other-copyedge-opened](other-copyedge-opened/scenario.json) | Enter the same formula before saving the workbook. Reopen it and fill down. | 0 | 0 |
| [DNA Calc / Relative references in copies and sorts](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-fml/src/reference/transform.rs#L1374-L1388) | [other-copyedge-reenter](other-copyedge-reenter/scenario.json) | Fill down, re-enter the displayed shorthand and fill again. Restore the explicit endpoints and repeat. | 12 | 0 |
| [DNA Calc / Relative references in copies and sorts](https://github.com/DnaCalc/DnaCalc/blob/35fcccdf919f0e8f5367811c674ebdfafa8f3922/crates/calc-fml/src/reference/transform.rs#L1374-L1388) | [other-copyedge-width](other-copyedge-width/scenario.json) | Enter both endpoints of a full row and fill right. Read the formula and its length. | 8 | 0 |

### Sorting a formula can shorten its range at the edge of a sheet

[Peter Lo, section 2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) warns about relative references to cells outside the sorted area. We tested what happens when sorting moves only part of a referenced range past the first or last row.

- In [clip](creator-sortrefs-clip/scenario.json), the first sort moves B3 up to B2. Excel changes `=SUM(F1:F3)` to `=SUM(F1:F2)` and returns 33 (`n:4040800000000000`). DNA Calc writes `=SUM(#REF!)` and returns `e:2023`. In Excel, editing F3 has no effect and editing F2 changes the sum to 36. Sorting back gives `=SUM(F2:F3)` and 61. The difference survives full calculation and rebuild.
- Excel keeps even a single surviving cell as `F1:F1`. If both cells leave the sheet, both engines return `#REF!`. Fixing the first row with `F$1` also gives agreement. At the bottom edge Excel shortens the range to `F1048575:F1048576` and counts two rows. DNA Calc returns `#REF!`.
- In [manual mode](creator-sortrefs-manual/scenario.json), both engines move the saved 66 with the formula at step 2. The formula texts already differ. Calculating B2 alone reveals 33 versus `#REF!` at step 3. The dependent C1 still shows 1 until ordinary calculation gives 34 versus `#REF!`. Across the six books, 20 formula texts differ in addition to the value comparisons below.

```powershell
cargo xtask scenario --case creator-sortrefs-bottom --case creator-sortrefs-clip --case creator-sortrefs-fixed --case creator-sortrefs-gone --case creator-sortrefs-manual --case creator-sortrefs-one --out target/sort-refs
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `3231776f0e1b` were compared across 6 workbooks and 37 states. Of 45 formula readings, 22 matched and 23 differed. A fresh Excel session reproduced all 37 states in 6 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-bottom](creator-sortrefs-bottom/scenario.json) | Move a formula down one row across the lower sheet boundary. Count the surviving rows and sort back. | 4 | 0 |
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-clip](creator-sortrefs-clip/scenario.json) | Move a sum up one row. Edit a cell that left the range and a cell still in it, then reverse the sort. | 6 | 0 |
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-fixed](creator-sortrefs-fixed/scenario.json) | Fix only the first row of the same range and repeat the edits and reverse sort. | 0 | 0 |
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-gone](creator-sortrefs-gone/scenario.json) | Move the same sum up two rows so neither cell of the reference remains on the sheet. | 0 | 0 |
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-manual](creator-sortrefs-manual/scenario.json) | Sort in manual mode, calculate just the moved formula, then calculate its dependent. | 9 | 0 |
| [Peter Lo / Sorting cells that contain formulas, §2.5](https://www.peter-lo.com/Teaching/CIHE-Excel/Chapter2.pdf#page=9) | [creator-sortrefs-one](creator-sortrefs-one/scenario.json) | Leave just one cell of the range on the sheet and sort back. | 4 | 0 |

### What-if tables can keep the previous results after an input formula changes

The [array check in DNA Calc](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) can return `#REF!` for every output when the table runs. These tests ask when Excel updates those outputs. Each table substitutes D4 (7) for B1 and evaluates both `=B1` and the independent `=40+2`.

- In [direct](other-trialform-direct/scenario.json), both engines open with `#REF!` in E4 and F4. At step 1 replace `=INDIRECT("A1")` with `=A1`. Both read the new formula and B1 stays 1. Excel keeps both errors (`e:2023`) through ordinary calculation. DNA Calc immediately returns 7 (`n:401c000000000000`) and 42 (`n:4045000000000000`). Full calculation restores agreement.
- The previous formula matters. Replace `=OFFSET(A1,0,0)` with `=INDIRECT("A1")` and Excel keeps 7 and 42 through ordinary calculation while DNA Calc returns two errors. Editing D4 to 11 brings both to `#REF!`. Start with `=A1` and the same replacement gives two errors immediately in both engines.
- Switching from `=A1` to INDIRECT and back leaves Excel showing the errors until an edit to A1. Even changing B1 from INDIRECT to `=2` leaves the errors in place through ordinary calculation, despite B1 changing value. Editing D4 then gives 11 and 42 in both engines.

```powershell
cargo xtask scenario --case other-trialform-control --case other-trialform-direct --case other-trialform-offset --case other-trialform-roundtrip --case other-trialform-value --out target/trial-forms
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `4c3f82c16004` were compared across 5 workbooks and 30 states. Of 150 formula readings, 134 matched and 16 differed. A fresh Excel session reproduced all 30 states in 5 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / What-if inputs and array formulas](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) | [other-trialform-control](other-trialform-control/scenario.json) | Start with a direct reference instead of OFFSET, then make exactly the same switch to INDIRECT and trial edit. | 0 | 0 |
| [DNA Calc / What-if inputs and array formulas](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) | [other-trialform-direct](other-trialform-direct/scenario.json) | Replace a saved INDIRECT input with a direct reference to the same cell. Compare ordinary and full calculation. | 4 | 0 |
| [DNA Calc / What-if inputs and array formulas](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) | [other-trialform-offset](other-trialform-offset/scenario.json) | Replace a saved OFFSET input with INDIRECT and change the trial value after ordinary calculation. | 4 | 0 |
| [DNA Calc / What-if inputs and array formulas](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) | [other-trialform-roundtrip](other-trialform-roundtrip/scenario.json) | Switch a direct input to INDIRECT and back. Change its precedent after ordinary calculation. | 4 | 0 |
| [DNA Calc / What-if inputs and array formulas](https://github.com/DnaCalc/DnaCalc/blob/4c3f82c16004d9c7e8e5b35aaf3c2eafde5a716e/crates/calc-engine/src/data_table.rs#L282-L296) | [other-trialform-value](other-trialform-value/scenario.json) | Replace INDIRECT with a constant formula that changes the input value. | 4 | 0 |

### A spill at a what-if input changes even an independent result

[GridCraft #3919](https://github.com/storytold/gridcraft/issues/3919) describes a table writing over an existing spill. These tests reverse the question. The result area is clear and stays separate from the spill. What if the input cell belongs to a dynamic array?

- [Use a spill child](gc-trialspill-child/scenario.json). B1 contains `=SEQUENCE(2)`. A one-input table tries 7 in B2. Its headers read `=B2` and `=40+2`. At open, Excel returns `#REF!` (`e:2023`) in **both** E4 and F4. DNA Calc returns 7 (`n:401c000000000000`) and 42. The original 1 and 2 remain in B1:B2 in both engines. [Creating the table after opening](gc-trialspill-create/scenario.json) reproduces the difference at step 1.
- [Grow into the input](gc-trialspill-grow/scenario.json). With a single row both engines accept B2 as the input. Growing to two rows changes both Excel results to errors. Shrinking back restores agreement at 11 and 42. Growing again restores the difference, which survives full calculation and rebuild.
- [Use the anchor itself](gc-trialspill-single/scenario.json). Even `=SEQUENCE(1)` produces the two trial errors in Excel. Changing it to `=1` keeps the displayed value and clears the errors. Restoring the array formula brings them back. The [scalar control](gc-trialspill-scalar/scenario.json), two literal cells and a trial applied to the height input all agree.

All 48 differences are trial results. The formulas and spill cells agree. Each table has two output columns so the independent calculation is visible alongside the input reader.

```text
cargo xtask scenario --case gc-trialspill-child --case gc-trialspill-grow --case gc-trialspill-single --case gc-trialspill-scalar --out target/trial-spills
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `d184250eb742` were compared across 8 workbooks and 47 states. Of 226 formula readings, 178 matched and 48 differed. A fresh Excel session reproduced all 47 states in 8 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-anchor](gc-trialspill-anchor/scenario.json) | Use the spill anchor as input. Shrink to one cell, replace the formula with a scalar and restore it. | 12 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-child](gc-trialspill-child/scenario.json) | Use the second cell of a two-row spill as the trial input. Compare a direct reader with an independent expression. | 8 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-create](gc-trialspill-create/scenario.json) | Create the table while its input is a spill child. Move the spill boundary off the input and back. | 8 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-fixed](gc-trialspill-fixed/scenario.json) | Use two constants in place of the spill. Repeat the edits from the growth case. | 0 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-grow](gc-trialspill-grow/scenario.json) | Expand a spill into the trial input, change the trial, shrink the spill and expand again. | 10 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-height](gc-trialspill-height/scenario.json) | Use the cell controlling the spill height as input, with all results outside the spill. | 0 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-scalar](gc-trialspill-scalar/scenario.json) | Start with a scalar formula returning the same value. Change the trial and the formula. | 0 | 0 |
| [gridcraft #3919](https://github.com/storytold/gridcraft/issues/3919) | [gc-trialspill-single](gc-trialspill-single/scenario.json) | Start with a one-cell SEQUENCE. Change the trial, switch to an equal scalar and switch back. | 10 | 0 |

### A what-if trial can count a subtotal that the worksheet skips

[Charles Williams](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) describes repeated calculation with substituted inputs. [Microsoft](https://support.microsoft.com/en-us/excel/functions/subtotal-function) explains how SUBTOTAL treats nested subtotals, hidden rows and filters. We asked whether the input cell still looks like a formula during a trial.

- In the [single-trial example](ms-trialinput-subtotal/scenario.json), A2 holds `=SUBTOTAL(9,A1)`. Both engines give 0 for the outer `=SUBTOTAL(9,A2)` in D4. At open, the table substitutes 7 for A2. Excel gives 7 (`n:401c000000000000`) in D5 while DNA Calc gives 0. The adjacent SUM trial gives 7 in both. Changing the trial to 11 gives 11 versus 0, even after a full calculation and rebuild. Replacing the inner subtotal with [SUM](ms-trialinput-sum/scenario.json) restores agreement. A subtotal in an [untaken IF branch](ms-trialinput-branch/scenario.json) also triggers the difference.
- [Hiding the input row](ms-trialinput-hide/scenario.json) makes both engines return 0 for code 109. Code 9 still differs. [Filtering the row out](ms-trialinput-filter/scenario.json) makes both codes agree at 0. The differences return when the filter is removed.
- [Inspecting a plain formula](cw-trialinput-inspect-formula/scenario.json) exposes the distinction even when the trial equals the original value. During the trial Excel returns FALSE for ISFORMULA and `#N/A` for FORMULATEXT. DNA Calc returns TRUE and `=A1`. Arithmetic agrees. Replacing the formula with its value clears both differences and re-entering it brings them back.

All seven cases use multiple result columns so the arithmetic control is visible alongside the test. In a separate exploratory table with only one result cell the readers disagreed on whether that cell held a formula even when the values matched. That observation is excluded from these counts. The recorded formula texts agree throughout this batch.

```text
cargo xtask scenario --case ms-trialinput-subtotal --case ms-trialinput-sum --case cw-trialinput-inspect-formula --out target/trial-inputs
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `d184250eb742` were compared across 7 workbooks and 36 states. Of 219 formula readings, 183 matched and 36 differed. A fresh Excel session reproduced all 36 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-trialinput-inspect-formula](cw-trialinput-inspect-formula/scenario.json) | Start with a trial equal to the formula result. Change the trial, replace the formula with its value, then restore it. Compare ISFORMULA, FORMULATEXT and arithmetic. | 10 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [cw-trialinput-inspect-value](cw-trialinput-inspect-value/scenario.json) | Start with a literal input equal to the first trial. Change the trial and then the input. Read the same three properties. | 0 | 0 |
| [Microsoft / SUBTOTAL remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-trialinput-branch](ms-trialinput-branch/scenario.json) | Keep the subtotal in an unselected IF branch of the input. Replace the formula with an equal constant and restore it. | 4 | 0 |
| [Microsoft / SUBTOTAL remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-trialinput-filter](ms-trialinput-filter/scenario.json) | Filter the input row out, change the trial and remove the filter. The table occupies separate rows. | 8 | 0 |
| [Microsoft / SUBTOTAL remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-trialinput-hide](ms-trialinput-hide/scenario.json) | Hide the input row, change the trial and show the row again. Compare both subtotal codes with SUM. | 10 | 0 |
| [Microsoft / SUBTOTAL remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-trialinput-subtotal](ms-trialinput-subtotal/scenario.json) | Use a subtotal as the input of a single trial. Read it through another subtotal and change the trial value. | 4 | 0 |
| [Microsoft / SUBTOTAL remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) | [ms-trialinput-sum](ms-trialinput-sum/scenario.json) | Replace the inner subtotal with SUM over the same cell. Keep the outer subtotal and trial identical. | 0 | 0 |

### Copying part of a spill in manual mode changes the next total

The [copy implementation](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) checks whether a selection reaches the last cell of a dynamic spill. That suggested checking what Excel shows at the destination before the copied formula recalculates.

1. In the [one-formula workbook](other-spillpaste-prefix/scenario.json), A1 contains `=SEQUENCE(3)`. Switch to manual calculation and copy A1:A2 to E1. At step 2, E1 shows 1 in both engines. Excel reports a spill covering E1:E2 and shows 2 (`n:4000000000000000`) in E2. DNA Calc reports no spill at E1 and leaves E2 empty.
2. [Calculate only H1](other-spillpaste-sum/scenario.json), which sums E1:G3. Excel returns 3 and DNA Calc returns 1. Ordinary workbook calculation produces E1:E3 in both engines and both totals become 6. Copying only the anchor, copying the entire spill or using automatic calculation gives matching readings throughout.
3. Copying the [first column](other-spillpaste-column/scenario.json) or the [top left square](other-spillpaste-corner/scenario.json) of a three-by-three spill reproduces the difference in two dimensions. Excel shows just the copied rectangle until calculation. Even with [a pending shrink](other-spillpaste-dirty/scenario.json), calculating the source alone leaves the copied values in place in Excel. Workbook calculation restores agreement in all five affected cases.

The comparison also records 16 missing spill cell readings separately from the formula differences. All formula texts matched.

```text
cargo xtask scenario --case other-spillpaste-prefix --case other-spillpaste-sum --case other-spillpaste-whole --out target/spill-copy
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `87706dc7dcb1` were compared across 8 workbooks and 55 states. Of 143 formula readings, 128 matched and 15 differed. A fresh Excel session reproduced all 55 states in 8 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-anchor](other-spillpaste-anchor/scenario.json) | Copy just the anchor in manual mode. Calculate the total before the workbook. | 0 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-auto](other-spillpaste-auto/scenario.json) | Copy the same two rows in automatic mode. | 0 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-column](other-spillpaste-column/scenario.json) | Take the entire first column of a square spill in manual mode. Calculate the destination total separately. | 3 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-corner](other-spillpaste-corner/scenario.json) | Copy the upper left two by two square of a three by three spill in manual mode. Calculate the destination total separately. | 3 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-dirty](other-spillpaste-dirty/scenario.json) | In manual mode request a shrink from three rows to one, then copy two rows. Calculate the total, the source and the workbook separately. | 5 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-prefix](other-spillpaste-prefix/scenario.json) | In manual mode copy the first two of three rows, including the anchor. No other inputs or readers. | 1 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-sum](other-spillpaste-sum/scenario.json) | Copy the first two rows in manual mode and calculate only the destination total before calculating the workbook. | 3 | 0 |
| [DNA Calc / Copying spill results](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1503-L1532) | [other-spillpaste-whole](other-spillpaste-whole/scenario.json) | Copy all three rows in manual mode. Calculate the total before the workbook. | 0 | 0 |

### Cutting a text formula to another sheet changes what a name means

[HyperFormula #1411](https://github.com/handsontable/hyperformula/issues/1411) asks which changed cells a cut and paste reports. That prompted a check of cells outside the destination. The [DNA Calc move logic](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) and its [text search](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L2507-L2514) suggested testing which spellings cause a local name to travel. The experiments compare worksheet values and formula text. They do not inspect a change list or the name table.

- [A quoted word](other-cutname-literal/scenario.json) is enough. Only Grid defines `UnitPrice`, pointing at A1 with value 2. On Out, C1 contains `=UnitPrice` and starts at `#NAME?` in both engines. At step 1 cut `="UnitPrice"` from Grid!B1 to Out!B1. The text agrees, yet C1 stays at `#NAME?` in Excel and becomes 2 (`n:4000000000000000`) in DNA Calc. A new reader in D1 reproduces the difference. Changing Grid!A1 to 11 changes both DNA Calc readers. [Joining two strings](other-cutname-joined/scenario.json) gives the same displayed text and the readers agree. A LET variable also leaves them in agreement.
- [A qualified reference](other-cutname-qualified/scenario.json) still reads Grid in both engines, but only DNA Calc resolves the unqualified readers on Out. With [INDIRECT](other-cutname-indirect/scenario.json), the moved cell itself gives Excel `#REF!` and DNA Calc 2. Moving [an unqualified reference](other-cutname-direct/scenario.json) makes all three cells follow Grid in both engines.
- [A workbook definition](other-cutname-global/scenario.json) changes the direct reference result. Excel follows Out!A1 from 7 to 17 while DNA Calc follows Grid!A1 from 2 to 11. Moving just the literal also redirects the two readers in DNA Calc. Giving Out its own local definition prevents that difference.

All five divergences persist through full calculation and dependency rebuild. The formula texts match throughout.

```text
cargo xtask scenario --case other-cutname-literal --case other-cutname-joined --case other-cutname-global --out target/cut-names
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `87706dc7dcb1` were compared across 9 workbooks and 57 states. Of 153 formula readings, 93 matched and 60 differed. A fresh Excel session reproduced all 57 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-direct](other-cutname-direct/scenario.json) | Use the actual local name in the moved formula. Change the cell it refers to. | 0 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-global](other-cutname-global/scenario.json) | Give UnitPrice a workbook definition as well as a Grid definition. Move a direct reference and edit the two inputs separately. | 17 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-indirect](other-cutname-indirect/scenario.json) | Use the text as the address in INDIRECT. Check the moved formula and two unqualified readers. | 14 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-joined](other-cutname-joined/scenario.json) | Build the same text from two strings. Neither string contains the full name. | 0 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-let](other-cutname-let/scenario.json) | Bind UnitPrice inside LET and return that variable. Check whether unrelated readers can resolve UnitPrice. | 0 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-literal](other-cutname-literal/scenario.json) | Move a formula returning the name as text. Compare an existing Out reader with one entered after the cut. | 9 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-qualified](other-cutname-qualified/scenario.json) | Qualify the name with its original sheet. Compare the moved formula with unqualified readers. | 9 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-shadow](other-cutname-shadow/scenario.json) | With a workbook definition present, move only the literal text. Edit the two inputs separately. | 11 | 0 |
| [DNA Calc / Cross-sheet cuts and local names](https://github.com/DnaCalc/DnaCalc/blob/87706dc7dcb16a36758dcaebb947077bd1f25a58/crates/calc-host/src/copy.rs#L1683-L1726) | [other-cutname-taken](other-cutname-taken/scenario.json) | Also define UnitPrice locally on Out. Check whether moving a literal changes which input the readers follow. | 0 | 0 |

### A spill chain can finish while its last reader is refused

[GridCraft #2320](https://github.com/storytold/gridcraft/issues/2320) reports stale results when arrays depend on spill children across multiple recalculation passes. The [DNA Calc rescheduling limit](https://github.com/DnaCalc/DnaCalc/blob/e89dc1312741762d44027f30595eea9a8cfc6cd6/crates/calc-engine/src/recalc.rs#L7292-L7369) suggested a separate question. How far does a single edit propagate when each array grows deterministically from one row to two? The tests count arrays, without assuming one internal pass per array.

Clear the zero under the rightmost `SEQUENCE(2)` at step 1. Each formula to its left reads only the second cell of its neighbour, ending with `=SEQUENCE(IF(B2=2,2,1))` in A1. With 32 arrays both engines return 2 in A4. With [33 arrays](gc-wave-backward-33/scenario.json), both produce 2 in A2, but DNA Calc refuses A4 (`=A2`) where Excel returns 2 (`n:4000000000000000`). Removing A4 gives complete agreement at 33. With [34 arrays and no outside reader](gc-wave-backward-34-bare/scenario.json), DNA Calc refuses A1 and leaves A2 empty. Excel spills 1 and 2 into A1:A2. Across the batch, seven observations of a missing spill cell are counted separately from formula refusals.

Ordinary calculation leaves the refusals in place. Full calculation restores agreement and the subsequent rebuild agrees. Changing a height input from 1 to 2 reproduces the failure without a blocker. Shrinking clears it and growing repeats it. All 34 arrays work left to right, or right to left when each neighbour uses `ROWS` on the preceding spill reference.

```text
cargo xtask scenario --case gc-wave-backward-32 --case gc-wave-backward-33 --case gc-wave-backward-34-bare --out target/spill-waves
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `e89dc1312741` were compared across 8 workbooks and 42 states. Of 1,440 formula readings, 1,426 matched and 0 differed. DNA Calc refused 14 readings. A fresh Excel session reproduced all 42 states in 8 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-32](gc-wave-backward-32/scenario.json) | Clear a zero blocking the first spill. 32 arrays run right to left using only the preceding second cell. Read the final child directly in A4. | 0 | 0 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-33](gc-wave-backward-33/scenario.json) | Clear a zero blocking the first spill. 33 arrays run right to left using only the preceding second cell. Read the final child directly in A4. | 0 | 2 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-33-bare](gc-wave-backward-33-bare/scenario.json) | Clear a zero blocking the first spill. 33 arrays run right to left using only the preceding second cell. No outside readers. | 0 | 0 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-34](gc-wave-backward-34/scenario.json) | Clear a zero blocking the first spill. 34 arrays run right to left using only the preceding second cell. Read the final child directly in A4. | 0 | 4 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-34-bare](gc-wave-backward-34-bare/scenario.json) | Clear a zero blocking the first spill. 34 arrays run right to left using only the preceding second cell. No outside readers. | 0 | 2 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-backward-34-input](gc-wave-backward-34-input/scenario.json) | Change the first height from 1 to 2, shrink and expand again. Each of the next 33 formulas reads the child to its right. A4 reads A2. | 0 | 6 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-forward-34](gc-wave-forward-34/scenario.json) | Clear a zero blocking the first spill. 34 arrays run left to right using only the preceding second cell. Read the final child directly in A4. | 0 | 0 |
| [gridcraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-wave-hash-34](gc-wave-hash-34/scenario.json) | Clear a zero blocking the first spill. 34 arrays run right to left using a spill reference. Read the final child directly in A4. | 0 | 0 |

### Showing a mix of visible and filtered rows

The [earlier example](cw-rowcalc-unhide/scenario.json) left open whether the number of rows selected mattered. These three-row lists separate the **mix of rows in the selection** from its size. The amounts are 2, 4 and 8. At step 1 the filter includes group x. At step 2 the Excel script sets Hidden to false for the selected entire rows in a single operation. Both SUBTOTAL codes 9 and 109 give the sums shown here.

| Groups in rows 2 to 4 | Rows requested | Excel before | Excel after | DNA Calc after |
|---|---|---:|---:|---:|
| y, y, x | [2 and 3, both excluded](cw-showmix-both/scenario.json) | 8 | 14 | 14 |
| x, y, x | [2 and 3, first included](cw-showmix-first/scenario.json) | 10 | 10 | 14 |
| y, x, x | [2 and 3, last included](cw-showmix-last/scenario.json) | 12 | 12 | 14 |
| y, x, y | [2 through 4, middle included](cw-showmix-middle/scenario.json) | 4 | 4 | 14 |
| x, y, x | [3 alone](cw-showmix-one/scenario.json) | 10 | 14 | 14 |

The two mixed pairs still differ after full calculation and rebuild. In the [edit recording](cw-showmix-edit/excel.json), replacing 4 with 40 and explicitly calculating D1:F1 leaves Excel at 10 and DNA Calc at 50. Showing row 3 alone brings both to 50. [Hiding row 3 by hand](cw-showmix-manual/scenario.json) instead of filtering makes the same mixed selection work in both engines. These observations come from formula results. The runner does not read the underlying row flags.

```text
cargo xtask scenario --case cw-showmix-both --case cw-showmix-first --case cw-showmix-edit --out target/show-mixed-rows
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `258c18e8a9d4` were compared across 7 workbooks and 40 states. Of 120 formula readings, 87 matched and 33 differed. A fresh Excel session reproduced all 40 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-both](cw-showmix-both/scenario.json) | Show rows 2 and 3 together when the filter has excluded both of them. | 0 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-edit](cw-showmix-edit/scenario.json) | After showing a mixed pair, change the excluded amount from 4 to 40. Explicitly calculate the readers, then show row 3 alone. | 9 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-first](cw-showmix-first/scenario.json) | Show the same pair with only row 2 already included. Leave the selection unchanged through full calculation and rebuild. | 9 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-last](cw-showmix-last/scenario.json) | Reverse which member of the pair is included. Compare both subtotal codes and the visible count. | 9 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-manual](cw-showmix-manual/scenario.json) | Hide row 3 by hand instead of filtering. Show the same mixed pair and compare subtotal codes 9 and 109. | 0 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-middle](cw-showmix-middle/scenario.json) | Show three rows whose endpoints are excluded but middle row is included. Then show the two endpoints separately. | 6 | 0 |
| [Charles Williams / AutoFilter and showing rows](https://decisionmodels.com/calcsecretsi.htm) | [cw-showmix-one](cw-showmix-one/scenario.json) | Select only row 3 for showing, with the same filter and initial data as the pair starting with a visible row. | 0 | 0 |

### Further calculation triggers and calculated columns

Across **86 workbooks and 681 states**, 36 workbooks produced different formula readings and two more encountered an unsupported edit in DNA Calc at `a881cec2d`. Of 2,930 formula readings, 2,420 matched, 415 differed and 95 were refused. One operation can affect several readers over many steps. The 23 formula text differences are tracked separately. A fresh Excel session for each batch reproduced the observations in all 38 affected workbooks and 16 controls.

| Experiment | Workbooks | With a difference or refusal | Different readings | Refused readings |
|---|---:|---:|---:|---:|
| [Unchanged writes and sorts](#sorting-an-already-sorted-list) | 14 | 2 | 12 | 0 |
| [Name and sheet operations](#assigning-the-same-name-definition-again) | 12 | 4 | 24 | 0 |
| [Legacy and array entry](#identical-input-text-through-formula-and-formula2) | 12 | 7 | 41 | 0 |
| [Table resizing](#extending-a-calculated-column-over-existing-data) | 12 | 5 | 42 | 95 |
| [Sort boundaries](#which-sorts-advance-the-counter) | 11 | 7 | 41 | 0 |
| [Calculation settings](#setting-automatic-mode-while-already-automatic) | 12 | 2 | 12 | 0 |
| [Existing values in a new table row](#what-survives-in-a-new-table-row) | 13 | 11 | 243 | 0 |

Three short examples show extra calculation passes in Excel. Try [assigning automatic mode again](cw-settings-automatic/scenario.json), [repeating a constant name definition](cw-action-name/scenario.json) and [sorting tied keys](ms-sortpass-ties/scenario.json). Each uses a one-iteration counter independent of the operation being tested. Its change reveals calculation passes even if an ordinary formula would return the same number.

### What survives in a new table row?

[The equal-value case](ms-expand-equal/scenario.json) starts with 35 just below a calculated column. The product for the new row is also 35. Extending the table gives the same number in both engines, but ISFORMULA already returns false in Excel and true in DNA Calc. Raising the rate from 7 to 11 leaves the Excel value at 35 and changes the DNA Calc value to 55. The [recorded Excel total](ms-expand-equal/excel.json) stays at 61 while DNA Calc reaches 81.

- Excel keeps existing zero, false, text, empty-string formulas and errors in the new row. In [the mixed case](ms-expand-mixed/scenario.json), it fills the two blanks around an existing 99 and keeps the 99.
- Even when [the existing formula computes the same product](ms-expand-same/scenario.json), FORMULATEXT distinguishes the original A1 references in Excel from the structured references in DNA Calc.
- [A blank result](ms-expand-blank/scenario.json) and [a column with no calculated formula](ms-expand-no-column/scenario.json) agree. [Explicitly reassigning the whole column](ms-expand-repair/scenario.json) restores agreement after expansion.

```text
cargo xtask scenario --case ms-expand-equal --case ms-expand-blank --case ms-expand-repair --out target/table-overrides
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 13 workbooks and 96 states. Of 935 formula readings, 692 matched and 243 differed. A fresh Excel session reproduced all 96 states in 13 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-blank](ms-expand-blank/scenario.json) | Grow a calculated column into a blank cell. Change the price and check the value, formula text and result type. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-empty](ms-expand-empty/scenario.json) | Grow a calculated column into a formula returning empty text. Change the price and check the value, formula text and result type. | 25 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-equal](ms-expand-equal/scenario.json) | Grow a calculated column into a number equal to the expected product. Change the price and check the value, formula text and result type. | 23 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-error](ms-expand-error/scenario.json) | Grow a calculated column into a formula returning an error. Change the price and check the value, formula text and result type. | 25 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-false](ms-expand-false/scenario.json) | Grow a calculated column into a logical false. Change the price and check the value, formula text and result type. | 30 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-manual](ms-expand-manual/scenario.json) | Expand onto a numeric override in manual mode. Calculate the column first and then the total before resuming automatic mode. | 32 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-mixed](ms-expand-mixed/scenario.json) | Grow by three rows in one operation with only the middle result occupied. Inspect the formula on both sides of the existing constant. | 18 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-no-column](ms-expand-no-column/scenario.json) | Keep the initial table column ordinary. Add a row containing its own formula and test whether a later input change reaches it. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-repair](ms-expand-repair/scenario.json) | Grow onto an existing override, then explicitly reassign the entire calculated column. Compare the discrepancy before and after replacement. | 10 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-same](ms-expand-same/scenario.json) | Grow a calculated column into a formula computing the same product with ordinary references. Change the price and check the value, formula text and result type. | 5 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-sum](ms-expand-sum/scenario.json) | Grow a calculated column into a different formula using the same two inputs. Change the price and check the value, formula text and result type. | 20 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-text](ms-expand-text/scenario.json) | Grow a calculated column into a text label. Change the price and check the value, formula text and result type. | 30 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-expand-zero](ms-expand-zero/scenario.json) | Grow a calculated column into a numeric zero. Change the price and check the value, formula text and result type. | 25 | 0 |

### Setting automatic mode while already automatic

[This workbook](cw-settings-automatic/scenario.json) consists of one counter, `=H1+1`, with iteration enabled and the limit set to one. In the [Excel recording](cw-settings-automatic/excel.json) assigning automatic mode twice advances H1 from 5 to 6 and then 7. DNA Calc stays at 5. An ordinary calculation advances both. Two more assignments increase the gap to four and it remains four after rebuild.

[Switching modes](cw-settings-toggle/scenario.json) isolates the repeated assignment. The two manual assignments and the first switch back to automatic agree. The next automatic assignment gives 7 in Excel versus 6 in DNA Calc. In contrast, [repeating the iteration flag](cw-settings-enable/scenario.json) advances both engines. The maximum iteration and maximum change cases also match.

```text
cargo xtask scenario --case cw-settings-automatic --case cw-settings-toggle --case cw-settings-enable --out target/automatic-again
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 102 states. Of 169 formula readings, 157 matched and 12 differed. A fresh Excel session reproduced all 40 states in 5 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-automatic](cw-settings-automatic/scenario.json) | Assign automatic mode when already automatic, calculate explicitly, then assign automatic twice again. | 7 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-chain](cw-settings-chain/scenario.json) | Watch the counter and a two-stage reader chain when the iteration limit changes. Repeat the same setting and then calculate normally. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-enable](cw-settings-enable/scenario.json) | Set iteration on three times without changing the limit. Compare the counter after each property write. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-full](cw-settings-full/scenario.json) | Alternate ordinary, full and dependency-rebuilding calculations without intervening edits. Observe the counter and an external dependent. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-limit](cw-settings-limit/scenario.json) | Write the same iteration limit twice. Raise it to three, repeat and lower it to one. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-manual](cw-settings-manual/scenario.json) | Change the maximum iteration count and maximum change while in manual mode. Explicitly calculate before switching back. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-manual-range](cw-settings-manual-range/scenario.json) | In manual mode calculate a constant, the counter, an independent formula and a reader. Then ask for the entire sheet. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-mixed](cw-settings-mixed/scenario.json) | Combine different calculation settings with a second, converging loop. Compare the fixed-size increment and the halved residual. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-other](cw-settings-other/scenario.json) | Calculate a sheet with constants only twice and then a sheet containing a circular counter. Compare manual and automatic modes. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-row-major](cw-settings-row-major/scenario.json) | Compare row-major and ordinary range calculation over the same counter and its leftward dependent. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-threshold](cw-settings-threshold/scenario.json) | Change and repeat the convergence threshold below a unit increment. The one-step counter cannot converge at any of these thresholds. | 0 | 0 |
| [Charles Williams / Controlling Excel calculation](https://decisionmodels.com/calcsecretse.htm) | [cw-settings-toggle](cw-settings-toggle/scenario.json) | Set manual mode twice, return to automatic twice and then toggle without intervening data edits. | 5 | 0 |

### Which sorts advance the counter?

[Four tied keys](ms-sortpass-ties/scenario.json) leave the distinct row labels in place. The Excel counter still runs from 5 to 9 across four sorts. DNA Calc stays at 5. Sorting [another sheet](ms-sortpass-other/scenario.json) also exposes a difference even though the sheet containing the counter has no reference to the sorted sheet.

Three controls narrow the result. With [a header and one data row](ms-sortpass-single/scenario.json), neither counter advances during sorting. Both [manual mode](ms-sortpass-manual/scenario.json) and [editing a key before sorting in manual mode](ms-sortpass-manual-dirty/scenario.json) agree. Across the batch all 41 differing readings are the counter H1. The ordinary position readers, subtotals and lookup results agree.

```text
cargo xtask scenario --case ms-sortpass-ties --case ms-sortpass-single --case ms-sortpass-other --out target/tied-sort
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 11 workbooks and 87 states. Of 207 formula readings, 166 matched and 41 differed. A fresh Excel session reproduced all 77 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-blank](ms-sortpass-blank/scenario.json) | Clear one sort key, repeat each direction, then restore a number at the final position. | 7 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-filtered](ms-sortpass-filtered/scenario.json) | Sort after filtering out small keys. Compare positions, subtotal and pass count when removing the filter. | 5 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-fixed](ms-sortpass-fixed/scenario.json) | Replace the iterative counter with ordinary formulas. Use the sorted order as the only input to a joined string and a lookup. | 0 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-hidden](ms-sortpass-hidden/scenario.json) | Hide a row by hand before reversing the order. Read the first label and both subtotal codes before revealing the row. | 5 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-manual](ms-sortpass-manual/scenario.json) | Repeat an unchanged sort in manual mode, calculate, then reverse twice before returning to automatic mode. | 0 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-manual-dirty](ms-sortpass-manual-dirty/scenario.json) | Edit the last key in manual mode and sort before recalculating a positional reader. Repeat the sort and calculate just the reader. | 0 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-other](ms-sortpass-other/scenario.json) | Sort an unrelated worksheet of constants. Observe a counter on a separate sheet. | 6 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-repeat-key](ms-sortpass-repeat-key/scenario.json) | Sort by different columns that produce the same row order. Then reverse the second key and repeat. | 6 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-single](ms-sortpass-single/scenario.json) | Use a header and a single data row. Neither direction can move any data. | 0 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-ties](ms-sortpass-ties/scenario.json) | Sort four equal numeric keys. Reverse the sort twice with distinct labels making any row movement visible. | 6 | 0 |
| [Microsoft / Range.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.range.sort) | [ms-sortpass-value-key](ms-sortpass-value-key/scenario.json) | A formula reads the first sorted key. Compare it with a position-independent total and the counter. | 6 | 0 |

### Extending a calculated column over existing data

[Growing a table](ms-columncalc-grow/scenario.json) gives a useful pair of observations. Both engines fill the first new blank result with 48. Extending the same table one more row reaches an existing 81 in C6. Excel keeps the constant. DNA Calc supplies the calculated column formula and returns 8. Changing the price then gives 81 versus 12. The totals are **273 versus 204** through rebuild. The [recording](ms-columncalc-grow/excel.json) includes an ISFORMULA reader so the test also distinguishes an equal-valued formula from an existing number.

[Shrinking and restoring](ms-columncalc-shrink/scenario.json) has a similar consequence. Excel keeps the 45 entered while the row was outside the table. DNA Calc restores a calculated result. In [the counter case](ms-columncalc-resize/scenario.json), requesting the table's existing size advances DNA Calc's counter at step 1 while Excel's stays at 5.

Two operations account for all 95 refused readings. DNA Calc declines [filtering a table](ms-columncalc-filter/scenario.json) and [assigning a multi-row array result to a calculated column](ms-columncalc-spill/scenario.json) at step 1. The shrink case also records three differences in formula text, counted separately from formula values.

```text
cargo xtask scenario --case ms-columncalc-grow --case ms-columncalc-shrink --case ms-columncalc-resize --out target/table-resize
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 96 states. Of 695 formula readings, 558 matched and 42 differed. DNA Calc refused 95 readings. A fresh Excel session reproduced all 53 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-exception](ms-columncalc-exception/scenario.json) | Override one calculated row with a constant. Edit its inputs, then replace the column formula and edit again. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-filter](ms-columncalc-filter/scenario.json) | Filter out a row before setting the calculated column, then edit a hidden input. Compare a total and a visible subtotal. | 0 | 47 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-grow](ms-columncalc-grow/scenario.json) | Extend a calculated column across existing inputs and then extend again over an explicit result. Read the new formulas and the total. | 12 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-hole](ms-columncalc-hole/scenario.json) | Clear an interior result, change its precedent and extend the table over a populated row. Restore the formula across all rows. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-manual](ms-columncalc-manual/scenario.json) | In manual mode change a price and then the column expression. Calculate the total alone before calculating the body. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-relative](ms-columncalc-relative/scenario.json) | Assign an A1-style relative expression to the entire data area. Edit each end, then replace it with a mixed reference. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-repeat](ms-columncalc-repeat/scenario.json) | Repeat the same calculated-column assignment, then change it to a mathematically equivalent expression. Count unrelated calculation passes. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-resize](ms-columncalc-resize/scenario.json) | Resize a table to its current bounds, extend it, request the same bounds again and shrink. Count calculation passes. | 2 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-rewrite](ms-columncalc-rewrite/scenario.json) | Change one member of a populated column to a different structured expression. Check whether the other rows follow. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-shrink](ms-columncalc-shrink/scenario.json) | Shrink to one data row. Edit a former member, restore the rectangle and compare old formulas outside the table. | 28 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-single](ms-columncalc-single/scenario.json) | Enter a structured formula into just the middle row of a blank table column. Change a different row and then replace the entire column. | 0 | 0 |
| [Microsoft / Use calculated columns in a table](https://support.microsoft.com/en-us/excel/use-calculated-columns-in-an-excel-table) | [ms-columncalc-spill](ms-columncalc-spill/scenario.json) | Assign a two-row result per table member, then return to a scalar expression. Observe table errors and the outside reader. | 0 | 48 |

### Identical input text through Formula and Formula2

The Excel script uses the legacy `Formula` property for `type` and the array-aware `Formula2` property for `formula`. In these cases D2 receives the same expression through both properties. H1 uses FORMULATEXT to read it back. All 41 disagreements in this batch are **values returned by H1**. The numeric results and spill children agree.

- [A scalar function](ms-dialect-scalar/scenario.json). Following legacy entry Excel returns `=SQRT(@A1:A3)` and DNA Calc returns `=SQRT(A1:A3)`. Switching to Formula2 restores agreement and switching back reproduces the difference through rebuild.
- [A nested scalar function](ms-dialect-nested/scenario.json). Excel inserts the operator inside SQRT even under SUM. In [the branch case](ms-dialect-branch/scenario.json), it appears before IF. In [the vector case](ms-dialect-vector/scenario.json), Excel inserts two operators.
- [A bare range](ms-dialect-range/scenario.json) and [explicit intersection](ms-dialect-explicit/scenario.json) agree throughout. These controls help distinguish a difference in translating the expression from a general inability to apply intersection.

```text
cargo xtask scenario --case ms-dialect-scalar --case ms-dialect-nested --case ms-dialect-range --out target/formula-entry
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 107 states. Of 630 formula readings, 589 matched and 41 differed. A fresh Excel session reproduced all 79 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-blocked](ms-dialect-blocked/scenario.json) | Leave an obstruction inside the potential output. Change the entry property, remove the obstruction and return to scalar evaluation. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-branch](ms-dialect-branch/scenario.json) | Select between a range and a scalar. Change the active branch before replacing the formula using the other property. | 5 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-explicit](ms-dialect-explicit/scenario.json) | Compare an explicit intersection with the one Excel inserts. Read the formula after replacing the same text twice. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-index](ms-dialect-index/scenario.json) | Use INDEX with row zero as a reference returning the whole range. Switch formula properties without changing the text. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-manual](ms-dialect-manual/scenario.json) | Rewrite a scalar as an array in manual mode, calculate just its readers and then its anchor. Reverse the switch before leaving manual mode. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-name](ms-dialect-name/scenario.json) | Repeat the property switch with a workbook name denoting a range. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-nested](ms-dialect-nested/scenario.json) | Contrast the intersection site inside a scalar function with the enclosing sum. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-offset](ms-dialect-offset/scenario.json) | Return a three-row reference from OFFSET, then compare implicit intersection with a dynamic spill. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-range](ms-dialect-range/scenario.json) | Enter the same reference through each Excel formula property. Read the inserted intersection operator and watch spill children disappear. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-row](ms-dialect-row/scenario.json) | Place the formula under the middle of a horizontal reference. Compare column selection with a horizontal spill. | 0 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-scalar](ms-dialect-scalar/scenario.json) | Pass a range to SQRT, switching between scalar and array evaluation before and after changing its inputs. | 6 | 0 |
| [Microsoft / Range.Formula and Formula2](https://learn.microsoft.com/en-us/office/vba/excel/concepts/cells-and-ranges/range-formula-vs-formula2) | [ms-dialect-vector](ms-dialect-vector/scenario.json) | Use an array constant in an arithmetic expression with a range. Check whether a scalar result or a spill survives each rewrite. | 6 | 0 |

### Assigning the same name definition again

[An unused constant name](cw-action-name/scenario.json) is enough. Adding `RateHere` with definition `=4` advances both counters from 5 to 6. Assigning `=4` twice more advances Excel to 8 and leaves DNA Calc at 6. Changing the value to 6 and deleting the name advance both. The gap remains through rebuild. [An existing name with a reader](cw-action-reader/scenario.json) shows a difference even when the very first edit repeats its definition. [Manual mode](cw-action-unused-manual/scenario.json) agrees throughout.

Two sheet operations need a qualification. At step 2 of [moving a sheet](cw-action-move/scenario.json), the requested position is already current. The Excel test script skips the move and DNA Calc advances the counter. In [the add and delete case](cw-action-tabs/scenario.json), the first insertion at the front advances Excel by one and DNA Calc by two. An Excel add step includes assigning the new tab name. These are differences in the operation sequences as executed by the runners.

The three distant edit controls match with and without names or cross-sheet references.

```text
cargo xtask scenario --case cw-action-name --case cw-action-reader --case cw-action-unused-manual --out target/name-passes
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 89 states. Of 143 formula readings, 119 matched and 24 differed. A fresh Excel session reproduced all 46 states in 6 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Changing defined names](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-alias](cw-action-alias/scenario.json) | Retarget an unused name to a different cell containing the same number. Rename the name and remove it. | 0 | 0 |
| [Charles Williams / Inserting or deleting cells](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-far-empty](cw-action-far-empty/scenario.json) | Edit empty axes on an unrelated second sheet, with no names or incoming references. | 0 | 0 |
| [Charles Williams / Inserting or deleting cells](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-far-name](cw-action-far-name/scenario.json) | Repeat the same distant axis edits with a defined name referring to the unchanged A1. | 0 | 0 |
| [Charles Williams / Inserting or deleting cells](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-far-reference](cw-action-far-reference/scenario.json) | Repeat the same distant axis edits with an incoming cross-sheet reference to the unchanged A1. | 0 | 0 |
| [Charles Williams / Sheet names and positions](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-linked](cw-action-linked/scenario.json) | Rename a referenced sheet, move it, then restore its name. Record formula text and the unrelated counter. | 0 | 0 |
| [Charles Williams / Sheet names and positions](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-manual](cw-action-manual/scenario.json) | In manual mode rename and move a referenced sheet, calculate the changed sheet alone and then the reader sheet. | 0 | 0 |
| [Charles Williams / Sheet names and positions](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-move](cw-action-move/scenario.json) | Move an unreferenced sheet across an adjacent sheet and back. Repeat the current position as a control. | 5 | 0 |
| [Charles Williams / Changing defined names](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-name](cw-action-name/scenario.json) | Create a constant name with no readers. Repeat its definition twice, change the value and delete it. | 6 | 0 |
| [Charles Williams / Changing defined names](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-reader](cw-action-reader/scenario.json) | Reassign and rename a name read by one cell, remove it and restore it. Compare the reader and independent counter. | 7 | 0 |
| [Charles Williams / Sheet names and positions](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-rename](cw-action-rename/scenario.json) | Rename an unreferenced sheet, assign its current spelling again, then restore the original name. | 0 | 0 |
| [Charles Williams / Sheet names and positions](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-tabs](cw-action-tabs/scenario.json) | Add two sheets with requested names and delete each. Each add includes the Excel script assigning the requested name. | 6 | 0 |
| [Charles Williams / Changing defined names](https://decisionmodels.com/calcsecretsi.htm) | [cw-action-unused-manual](cw-action-unused-manual/scenario.json) | Repeat a name definition in manual mode, calculate, then delete the unused name and resume automatic mode. | 0 | 0 |

### Sorting an already sorted list

[An ordered block of constants](ms-pass-sort/scenario.json) and [a block with relative formulas](ms-pass-sort-formula/scenario.json) give the same result. H1 contains `=H1+1` with one iteration allowed. No sorted cell is a precedent of H1. Compare the change from the recorded starting value, since opening the workbook itself can advance a counter.

| Operation | Excel H1 | DNA Calc H1 |
|---|---:|---:|
| Open | 5 | 5 |
| Ascending, already ordered | 6 | 5 |
| Ascending again | 7 | 5 |
| Descending, rows move | 8 | 6 |
| Descending again | 9 | 6 |
| Full calculation | 10 | 7 |
| Rebuild | 11 | 8 |

Only the sort that moves rows advances DNA Calc's counter during these four sorts. The other twelve workbooks agree, including [writing an identical number](ms-pass-input/scenario.json) and [clearing empty cells](ms-pass-clear/scenario.json). These tests extend Microsoft's list of calculation triggers with operations whose effect on the grid can be empty.

```text
cargo xtask scenario --case ms-pass-sort --case ms-pass-sort-formula --case ms-pass-input --out target/sort-passes
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 14 workbooks and 104 states. Of 151 formula readings, 139 matched and 12 differed. A fresh Excel session reproduced all 30 states in 4 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-clear](ms-pass-clear/scenario.json) | Clear an empty cell, clear a populated one twice, then clear a larger empty block. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-copy](ms-pass-copy/scenario.json) | Copy an equal constant over an existing value, repeat, then copy into a blank and back. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-fill](ms-pass-fill/scenario.json) | Fill identical values down and across a populated rectangle twice in each direction. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-formula](ms-pass-formula/scenario.json) | Re-enter a formula, replace it by a different expression with the same result, then replace it by a number. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-input](ms-pass-input/scenario.json) | Write the same number twice, change it, then repeat the new number. No formulas depend on that input. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-manual](ms-pass-manual/scenario.json) | In manual mode, mix unchanged writes and clears with calculation and a return to automatic mode. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-paste](ms-pass-paste/scenario.json) | Repeat Paste Values, first over a formula with the same result, then over an identical constant. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-range](ms-pass-range/scenario.json) | Calculate a blank cell, a constant, an independent formula, and the whole sheet in automatic mode. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-reference](ms-pass-reference/scenario.json) | Change a precedent and then repeat the same value with an ordinary formula dependent and an independent counter. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-sort](ms-pass-sort/scenario.json) | Sort an already ordered block twice, reverse it, then repeat that sort. | 6 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-sort-formula](ms-pass-sort-formula/scenario.json) | Repeat both sorts with a relative formula column inside the range. | 6 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-text](ms-pass-text/scenario.json) | Repeat a text value, change only its case, then switch to Boolean and repeat. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-unused-axis](ms-pass-unused-axis/scenario.json) | Insert and remove empty rows and columns well outside the used range. | 0 | 0 |
| [Microsoft / What triggers recalculation](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) | [ms-pass-unused-strip](ms-pass-unused-strip/scenario.json) | Insert and delete individual blank strips beyond the used range in each direction. | 0 | 0 |

### Row visibility and recalculation

Across 78 new workbooks and 680 states, **37 workbooks differed** between Excel and DNA Calc at `a881cec2d`. Of 4,131 formula readings, 3,600 matched and 531 differed. None were refused. One discrepancy can affect several cells and persist over many steps. A second Excel session for each batch reproduced 431 states across the 37 differing cases and 13 controls.

| Experiments | Workbooks | With differences | Formula readings that differed |
|---|---:|---:|---:|
| [Manual hiding, filters and aggregate options](#hidden-rows-and-filtered-rows) | 23 | 3 | 22 |
| [Repeating a filter or a hide operation](#repeating-a-filter-or-a-hide-operation) | 12 | 5 | 88 |
| [Helpers and dynamic arrays](#visibility-through-helper-formulas) | 10 | 2 | 38 |
| [Spill references and explicit ranges](#a-hidden-spill-child-and-two-addresses-for-the-same-range) | 12 | 10 | 82 |
| [Recalculation outside the selected rows](#which-visibility-commands-trigger-another-calculation) | 12 | 10 | 201 |
| [Matching filter keys](#matching-filter-keys) | 9 | 7 | 100 |

Start with [one circular cell](cw-rowpass-count/scenario.json) to observe calculation passes, [a spill and its rectangle](creator-spillhide-rebuild/scenario.json) to isolate when a result becomes stale, and [hiding before filtering](creator-visibility-mixed/scenario.json) for the difference between manual and filtered visibility.

### Matching filter keys

The amounts are 2, 4, 8, 16 and 32 in row order. Each subtotal uniquely identifies which rows Excel and DNA Calc included. These observations apply to the AutoFilter criteria passed by the test script.

- [Blanks](creator-filterkey-blanks/scenario.json). The blank filter gives 14 in Excel and 2 in DNA Calc. Excel includes the missing key, the empty formula result and the ordinary space. Neither includes the nonbreaking space or zero.
- [Numbers stored as text](creator-filterkey-numeric/scenario.json). Filtering for `=2` gives 54 versus 62. The extra 8 comes from text `02`. In Excel, `<>2` then gives 44, so equality and inequality do not split this mixed column into complementary sets.
- [Error values and labels](creator-filterkey-error/scenario.json). For `=#N/A` Excel includes the error and the text with that spelling, giving 6. DNA Calc gives 2.
- [Spaces](creator-filterkey-spaces/scenario.json). For `=a` Excel gives 30 and DNA Calc gives 6. Excel includes leading and trailing ordinary spaces in this example.

```text
cargo xtask scenario --case creator-filterkey-blanks --case creator-filterkey-numeric --case creator-filterkey-error --out target/filter-keys
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 9 workbooks and 78 states. Of 608 formula readings, 508 matched and 100 differed. A fresh Excel session reproduced all 78 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-blanks](creator-filterkey-blanks/scenario.json) | Select blanks and non-blanks among a missing key, an empty formula result, two kinds of space and a numeric zero. | 15 | 0 |
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-boolean](creator-filterkey-boolean/scenario.json) | Filter a logical constant, logical formula, text TRUE, number one and false. Compare equality and negation. | 5 | 0 |
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-error](creator-filterkey-error/scenario.json) | Filter actual errors alongside text with the same spelling. Replace an error with its text while filtered. | 20 | 0 |
| [Ablebits / Filter data with wildcards](https://www.ablebits.com/office-addins-blog/excel-wildcard-find-replace-filter-formulas/) | [creator-filterkey-literal](creator-filterkey-literal/scenario.json) | Compare literal question mark, asterisk and tilde with single-character and unrestricted patterns. | 0 | 0 |
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-numeric](creator-filterkey-numeric/scenario.json) | Compare a number and its text representations with leading zeroes and formula results. Try equality, inequalities and a pattern. | 5 | 0 |
| [Ablebits / Filter data with wildcards](https://www.ablebits.com/office-addins-blog/excel-wildcard-find-replace-filter-formulas/) | [creator-filterkey-spaces](creator-filterkey-spaces/scenario.json) | Test equality with a leading or trailing space and compare the results with a text wildcard. | 25 | 0 |
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-switch](creator-filterkey-switch/scenario.json) | Keep a blank criterion active while a formula changes from empty text to a word and back. Reapply after each change. | 20 | 0 |
| [Ablebits / Filter data with wildcards](https://www.ablebits.com/office-addins-blog/excel-wildcard-find-replace-filter-formulas/) | [creator-filterkey-wild-number](creator-filterkey-wild-number/scenario.json) | Test one-character and prefix patterns on stored numbers and text digits. Invert the prefix pattern. | 0 | 0 |
| [Ablebits / Filter blank and non-blank cells](https://www.ablebits.com/office-addins-blog/excel-filter-add-use-remove/) | [creator-filterkey-zero](creator-filterkey-zero/scenario.json) | Filter by zero and by blanks. Compare a genuine zero with an empty key, a text zero, false and a zero-length formula result. | 10 | 0 |

### Which visibility commands trigger another calculation?

[One cell is enough](cw-rowpass-count/scenario.json). Set the iteration limit to one and enter `=A3+1` in A3. Compare changes from the saved opening state. Nothing else in this workbook depends on row visibility.

| Command | Excel A3 | DNA Calc A3 |
|---|---:|---:|
| Open | 5 | 5 |
| Hide row 3 | 6 | 6 |
| Hide again | 7 | 6 |
| Hide a third time | 8 | 6 |
| Show row 3 | 9 | 7 |
| Show again | 9 | 7 |
| Calculate | 10 | 8 |
| Full calculation | 11 | 9 |
| Rebuild | 12 | 10 |

In this [Excel recording](cw-rowpass-count/excel.json), repeating Hide advances the counter and repeating Show leaves it alone. The gap persists because subsequent calculations advance both engines by the same amount. A [converging formula](cw-rowpass-direct/scenario.json) also gives different values.

The effect reaches beyond the selected rows. Repeatedly hiding [an unused row](cw-rowpass-empty/scenario.json) or [a row on another sheet](cw-rowpass-sheet/scenario.json) changes the iterative formulas on Grid. The two manual calculation controls match throughout. This narrows the discrepancy to when calculation runs in these examples.

```text
cargo xtask scenario --case cw-rowpass-count --case cw-rowpass-sheet --case cw-rowpass-manual --out target/visibility-passes
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 105 states. Of 369 formula readings, 168 matched and 201 differed. A fresh Excel session reproduced all 105 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-again](cw-rowpass-again/scenario.json) | Reapply a filter with no edits, then after changing a filtered value without changing its group. All iterative cells lie outside the filter columns. | 28 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-all](cw-rowpass-all/scenario.json) | Choose a numeric filter that accepts every value twice. Reapply it and then remove it. | 24 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-block](cw-rowpass-block/scenario.json) | Repeat a two-row hide and then hide a partially overlapping block. Show a subset twice. | 28 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-count](cw-rowpass-count/scenario.json) | Repeat a hide operation with a nonconverging counter as the sole formula. Each iteration adds exactly one. | 7 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-direct](cw-rowpass-direct/scenario.json) | Change visibility with neither a subtotal nor a dependent of the iterative formula. Observe the circular cell itself. | 6 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-empty](cw-rowpass-empty/scenario.json) | Hide and show an unused row well below the used range twice. No visibility functions are present. | 24 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-equivalent](cw-rowpass-equivalent/scenario.json) | Switch between two different filter criteria that leave the same rows visible, then reapply and remove the filter. | 20 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-manual](cw-rowpass-manual/scenario.json) | Issue repeated hide and show commands in manual mode. Calculate once for each pair of commands. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-manual-filter](cw-rowpass-manual-filter/scenario.json) | Apply and reapply the same criterion in manual mode. Calculate before and after removing the filter. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-other](cw-rowpass-other/scenario.json) | Filter a second sheet containing only constants. Repeat the filter and reapply it while reading first-sheet iterations. | 24 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-sheet](cw-rowpass-sheet/scenario.json) | Hide a row on a second sheet containing only constants. The first sheet holds all iterative formulas. | 24 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowpass-visible](cw-rowpass-visible/scenario.json) | Start by showing an already visible populated row twice, then hide it twice and show it again. | 16 | 0 |

### A hidden spill child and two addresses for the same range

[Five consecutive numbers](creator-spillhide-rebuild/scenario.json) isolate a difference in when the two totals update. B2 contains `=SEQUENCE(C1)` with C1 set to 5. Hiding row 6 hides the 5. The [Excel recording](creator-spillhide-rebuild/excel.json) shows the following results.

| Step | Excel SUBTOTAL(109,B2#) | Excel SUBTOTAL(109,B2:B6) | DNA Calc for both |
|---|---:|---:|---:|
| Open | 15 | 15 | 15 |
| Hide row 6 | 15 | 10 | 10 |
| Calculate | 15 | 10 | 10 |
| Calculate full | 10 | 10 | 10 |
| Rebuild | 10 | 10 | 10 |

The corresponding AGGREGATE maximum is 5 versus 4 until full calculation. Even [calculating the reader directly](creator-spillhide-range/scenario.json) leaves the discrepancy in Excel. [Clearing a blocked spill while hidden](creator-spillhide-blocked/scenario.json) reverses the direction on reveal. Excel keeps 10 while DNA Calc returns 15. The [control without spill operators](creator-spillhide-nohash/scenario.json) agrees throughout.

```text
cargo xtask scenario --case creator-spillhide-rebuild --case creator-spillhide-blocked --case creator-spillhide-nohash --out target/hidden-child
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 99 states. Of 643 formula readings, 561 matched and 82 differed. A fresh Excel session reproduced all 99 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-anchor](creator-spillhide-anchor/scenario.json) | Hide the anchor first. Hide two more children and show the anchor while its children remain hidden. | 6 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-blocked](creator-spillhide-blocked/scenario.json) | Start with the spill blocked. Hide the blocking row, clear the obstruction while hidden, then reveal it. | 3 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-filter](creator-spillhide-filter/scenario.json) | Filter the adjacent group column so only children are excluded. Reapply, remove and switch to manual hiding of the same rows. | 6 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-indirect](creator-spillhide-indirect/scenario.json) | Compare INDIRECT, INDEX and OFFSET references reaching the same child whose visibility changes. | 10 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-input](creator-spillhide-input/scenario.json) | Hide a spill child, edit the original source at the matching position, then restore visibility. Compare the source subtotal too. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-manual](creator-spillhide-manual/scenario.json) | Hide a child in manual mode, calculate the rectangle, then the spill reference. Show the child and calculate normally. | 6 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-matrix](creator-spillhide-matrix/scenario.json) | Hide a row of a rectangular spill. Compare the spill sum with an explicit two-column region. | 4 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-name](creator-spillhide-name/scenario.json) | Compare a name for the spill and a name for the fixed rectangle with their direct counterparts. | 14 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-nohash](creator-spillhide-nohash/scenario.json) | Compare only explicit ranges and a single child reference, without any spill operators in the readers. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-range](creator-spillhide-range/scenario.json) | Calculate the downstream difference, the spill reader and the child range separately after hiding a child. | 18 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-rebuild](creator-spillhide-rebuild/scenario.json) | Hide only a child and leave it hidden through ordinary calculation, full calculation and rebuild. | 6 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-spillhide-resize](creator-spillhide-resize/scenario.json) | Shrink the spill past a hidden child and grow back across it. Then change only the hidden state. | 9 | 0 |

### Visibility through helper formulas

[One subtotal per row](creator-vismask-helper/scenario.json) and [MAP over INDEX references](creator-vismask-index/scenario.json) both expose the same difference after hiding a row and then applying a filter. In the helper version at step 2, Excel's C4 is 1 and DNA Calc's is 0. The FILTER result starts with 2 in both engines, but its second element is 8 versus 32. A comparison of the top left value alone would miss the disagreement. Excel returns three elements totalling 42 and DNA Calc two totalling 34. The MAP version also gives those counts and totals.

The other eight cases match, including [a table column](creator-vismask-table/scenario.json) and [a named LAMBDA](creator-vismask-lambda/scenario.json).

```text
cargo xtask scenario --case creator-vismask-helper --case creator-vismask-index --out target/visibility-helpers
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 10 workbooks and 91 states. Of 469 formula readings, 431 matched and 38 differed. A fresh Excel session reproduced all 36 states in 4 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-blank](creator-vismask-blank/scenario.json) | Use an empty string, true blank and zero as visibility probes. Compare a mask based on labels with one based on amounts. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-byrow](creator-vismask-byrow/scenario.json) | Compare BYROW over the original cells and over a calculated array with a reference selected by INDEX. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-helper](creator-vismask-helper/scenario.json) | Use one helper per row to drive a FILTER spill and a sum. Compare helper values, spill length and a single direct subtotal. | 22 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-index](creator-vismask-index/scenario.json) | Use MAP with INDEX on row numbers. Compare the mask spill with a direct count and weighted sum. | 16 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-indirect](creator-vismask-indirect/scenario.json) | Compare a direct row with INDIRECT and OFFSET before and after an address change. Hide the old and new target separately. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-lambda](creator-vismask-lambda/scenario.json) | Pass a single cell to a named LAMBDA and a local LET. Compare direct SUBTOTAL and an explicitly computed argument. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-manual](creator-vismask-manual/scenario.json) | Change the visibility mask in manual mode. Calculate the consumer first, then the spill anchor, then the consumer again. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-offset](creator-vismask-offset/scenario.json) | Use a vector of single-row OFFSET references to build a visibility mask. Compare a conditional count, a weighted sum and ordinary COUNTIF. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-relative](creator-vismask-relative/scenario.json) | Use a caller-relative name in one-cell subtotals. Copy down and compare the helper column with an explicit reference. | 0 | 0 |
| [Exceljet / Count visible rows with criteria](https://exceljet.net/formulas/count-visible-rows-with-criteria) | [creator-vismask-table](creator-vismask-table/scenario.json) | Hide table members while comparing a structured reference and the same cells in ordinary address notation. | 0 | 0 |

### Repeating a filter or a hide operation

Charles Williams describes recalculation after repeated filter selections and changes to row visibility. These tests use one iteration per calculation and four circular formulas that each halve their distance from 100. They expose an extra pass even if the visible rows do not change.

- At step 2 of [applying the same filter twice](cw-rowcalc-same/scenario.json), C2, C3 and C4 inside the list and C7 outside it are all 99.21875 in Excel and 98.4375 in DNA Calc. [Hiding an already hidden row](cw-rowcalc-hide/scenario.json) gives the same split. The [ordinary calculation control](cw-rowcalc-control/scenario.json) matches throughout.
- [Filtering for blanks](cw-rowcalc-empty/scenario.json) includes both an empty string from a formula and an empty cell in Excel. DNA Calc counts only the latter toward the subtotal, giving 4 instead of 6. After editing that cell and reapplying, the totals are 2 versus 0.
- [Showing a filtered row by hand](cw-rowcalc-unhide/scenario.json) makes both subtotal codes return 46 in Excel while DNA Calc still reports 42. Reapplying the filter restores agreement.

```text
cargo xtask scenario --case cw-rowcalc-control --case cw-rowcalc-same --case cw-rowcalc-hide --out target/repeated-filter
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 103 states. Of 741 formula readings, 653 matched and 88 differed. A fresh Excel session reproduced all 62 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-bounds](cw-rowcalc-bounds/scenario.json) | Combine criteria on two fields, replace one criterion, then edit a key and reapply. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-control](cw-rowcalc-control/scenario.json) | Perform only ordinary calculation passes on the same single-step iterative formulas used by the filter and hide tests. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-empty](cw-rowcalc-empty/scenario.json) | Filter for empty then nonempty fields. Compare a missing key, empty text, zero and a Boolean. | 12 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-formula-key](cw-rowcalc-formula-key/scenario.json) | Filter a computed column, edit a precedent to reverse two decisions and compare ordinary calculation with explicitly reapplying the filter. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-hide](cw-rowcalc-hide/scenario.json) | Repeat hide and show on the same row. Observe the selected iterative cell, its neighbours and an outside control. | 35 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-manual](cw-rowcalc-manual/scenario.json) | Filter in manual mode. Calculate an ordinary SUM and then only the visibility-sensitive subtotal before clearing the filter. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-none](cw-rowcalc-none/scenario.json) | Exclude all data. Compare counts, errors and a dependent IFERROR on restoring a single matching row. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-outside](cw-rowcalc-outside/scenario.json) | Place the subtotal inputs outside the AutoFilter columns but on the same rows. Keep one input beneath the filter range. | 0 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-same](cw-rowcalc-same/scenario.json) | Repeat the identical filter, reapply it, then clear it. Use single-step iterative formulas inside and outside the range to expose recalculation. | 30 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-swap](cw-rowcalc-swap/scenario.json) | Switch from one group to another with an extra manually hidden row. Check the effect of removing the filter. | 8 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-unhide](cw-rowcalc-unhide/scenario.json) | Manually show a filtered-out row, reapply, show all rows and then remove the filter. Compare 9 and 109 throughout. | 3 | 0 |
| [Charles Williams / Autofilter and row visibility](https://decisionmodels.com/calcsecretsi.htm) | [cw-rowcalc-wildcard](cw-rowcalc-wildcard/scenario.json) | Filter with a wildcard, escape it for a literal match and invert the condition. Compare the subtotal and a separate COUNTIF. | 0 | 0 |

### Hidden rows and filtered rows

The Excel test script now performs the same visibility steps as the DNA runner. `hide-rows` and `show-rows` take a sheet, a one-based first row and a count. `filter` takes a range including its header, a one-based field and a condition. `filter-again` reapplies the sheet filter and `filter-off` removes it. The comparisons below measure formula results after each operation. They do not compare the row flags directly.

- [Hide before filtering](creator-visibility-mixed/scenario.json). Row 4 contributes 8. Hiding it and then applying a filter that accepts it gives 42 in Excel and 34 in DNA Calc for `SUBTOTAL(109,B2:B6)`. Reapplying and removing the filter exposes further differences.
- [Filter before hiding](creator-hiddenagg-filtered/scenario.json). Hiding a matching row under an active filter changes even `SUBTOTAL(9,B2:B6)` to 34 in Excel. DNA Calc keeps 42. After the filter is removed, Excel gives 69 and DNA Calc gives 61 for the four odd AGGREGATE options.
- [Hide the last spill child](creator-hiddenagg-spill/scenario.json). At step 1, `SUBTOTAL(109,B2#)` still reads 15 in Excel and reads 10 in DNA Calc. The largest value via `B2#` reads 5 versus 4. The same ranking over `B2:B6` agrees. Hiding the anchor next brings the results together.

The [eleven pairs of SUBTOTAL codes](creator-visibility-pairs/scenario.json) agree through hiding all rows and restoring a single row. The [eight AGGREGATE options](creator-hiddenagg-matrix/scenario.json) also agree when a hidden error is repaired.

```text
cargo xtask scenario --case creator-visibility-mixed --case creator-hiddenagg-filtered --case creator-hiddenagg-spill --out target/row-visibility
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 23 workbooks and 204 states. Of 1,301 formula readings, 1,279 matched and 22 differed. A fresh Excel session reproduced all 51 states in 6 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-areas](creator-hiddenagg-areas/scenario.json) | Use separate ranges, overlapping arguments and a union. Hide shared and unshared observations separately. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-average](creator-hiddenagg-average/scenario.json) | Compare all AVERAGE options when only a nested result remains visible, then when no input is visible. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-coerce](creator-hiddenagg-coerce/scenario.json) | Pass the same numbers directly, through arithmetic, through INDEX and through a reference operator to LARGE. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-filtered](creator-hiddenagg-filtered/scenario.json) | Run all SUM options on a filtered list. Apply a manual hide to a surviving row and compare before and after removing the filter. | 7 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-indirect](creator-hiddenagg-indirect/scenario.json) | Compare name, INDIRECT and OFFSET references with a direct reference to the hidden row. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-manual](creator-hiddenagg-manual/scenario.json) | Calculate the outer reader, then only one of two totals in manual mode. Recalculate the sheet after revealing a row. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-matrix](creator-hiddenagg-matrix/scenario.json) | Test all eight options for SUM. Hide the error, a subtotal containing it and an aggregate in turn. Repair the error while hidden. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-options](creator-hiddenagg-options/scenario.json) | Change the option cell while a nested result, a number and an error are hidden. Restore the error on its own. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-rank](creator-hiddenagg-rank/scenario.json) | Compare all eight options for second largest with errors and nested totals. Hide and restore them individually. | 0 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-spill](creator-hiddenagg-spill/scenario.json) | Compare a spill reference with its rectangle and an array generated inside LARGE. Hide a child, then the anchor and resize. | 2 | 0 |
| [Excel Off The Grid / AGGREGATE options](https://exceloffthegrid.com/aggregate-the-best-excel-function-youre-not-using/) | [creator-hiddenagg-statistics](creator-hiddenagg-statistics/scenario.json) | Compare median, inclusive percentile and exclusive quartile when hidden observations change the interpolation points. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-blocks](creator-visibility-blocks/scenario.json) | Hide overlapping blocks, show just the middle, edit the remaining hidden number and reveal it. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-counter](creator-visibility-counter/scenario.json) | Count empty text, a true blank, zero, a Boolean and an error. Hide the error before changing the other rows. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-filter](creator-visibility-filter/scenario.json) | Filter two rows out, edit their values and change a group while the filter is active. Reapply the same filter before removing it. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-function](creator-visibility-function/scenario.json) | Switch a live function code between manual-hide policies without unhiding the input. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-horizontal](creator-visibility-horizontal/scenario.json) | Hide the only row in a horizontal subtotal. Compare two single cells, a horizontal range and separate arguments. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-manual](creator-visibility-manual/scenario.json) | In manual mode calculate the downstream difference before the visibility-sensitive total. Reverse the process on reveal. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-manual-input](creator-visibility-manual-input/scenario.json) | Edit a visible input in manual mode, hide an unrelated row and then hide the edited input before calculating. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-mixed](creator-visibility-mixed/scenario.json) | Use manual hiding before a filter, while the filter is active and after removing it. | 13 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-multi](creator-visibility-multi/scenario.json) | Compare separate and overlapping range arguments, an intersection and a union while rows disappear. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-pairs](creator-visibility-pairs/scenario.json) | Run all eleven pairs of SUBTOTAL codes over identical rows. Hide every value and restore one row before the rest. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-self](creator-visibility-self/scenario.json) | Hide the subtotal formula itself, then hide the source and reveal the formula first. Watch an external dependent. | 0 | 0 |
| [Exceljet / SUBTOTAL function](https://exceljet.net/functions/subtotal-function) | [creator-visibility-sheet](creator-visibility-sheet/scenario.json) | Hide equal row numbers on the reader and source sheets separately. Compare the same total evaluated on both sheets. | 0 | 0 |

### Calculation after edits and circular spills

Across these six batches, 29 of 70 new workbooks differed in a replay of 645 states. Of 2,698 formula readings, 2,390 matched, 274 returned different values and 34 were refused. Repeated readings of one difference can count many times. All 29 differing workbooks and 14 controls reproduced in fresh Excel sessions. The results below also cover [moving formulas](#moving-formulas-before-recalculation) and [name scope](#which-name-does-an-edit-change).

### When a spill reads its own output

These 25 follow-ups to [GridCraft #3401](https://github.com/storytold/gridcraft/issues/3401) separate the position of the anchor from the history of the formula. The original report motivated the experiments. The results here come from the new workbooks.

- **Enter a formula inside its source.** In [the smallest horizontal case](gc-footprint-row/scenario.json), put 11 in A1 and enter `=A1:C1` in B1. Excel returns numeric zero with no children. DNA Calc returns 11 and spills. All 16 variations gave zero with no spill in Excel, including a vertical range, corners, edge positions, INDEX and OFFSET. The difference survives a rebuild and disappears when the source moves clear.
- **Let only children overlap.** With [B3 reading C1:E5](gc-fringe-east/scenario.json), Excel records a spill but both `IFERROR` readers of `B3#` return their fallback of -1. After C1 changes from 11 to 21, B3 stays at 11 in Excel and becomes 21 in DNA Calc. In the [non-overlapping control](gc-fringe-separate/scenario.json), both update.
- **Switch an existing spill to a circular source.** At step 2, [replacing the formula](gc-fringe-warm-direct/excel.json) clears the children and sets B3 to zero in Excel. Even then its reader H3 still shows 7. [Switching an IF branch](gc-fringe-warm-if/excel.json) instead retains B3 at 7 and C4 at 13 through the rebuild at step 5. DNA Calc then has 19 and 0. CHOOSE, INDIRECT and OFFSET reproduce the retained values.

The spill comparisons also flag 1,270 different child readings. Keep these separate from the formula totals.

```text
cargo xtask scenario --case gc-footprint-row --case gc-fringe-east --case gc-fringe-warm-direct --case gc-fringe-warm-if --out target/spill-history
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 25 workbooks and 292 states. Of 615 formula readings, 377 matched and 238 differed. A fresh Excel session reproduced all 292 states in 25 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-arithmetic](gc-footprint-arithmetic/scenario.json) | Test the same centre with arithmetic on the source. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-bottom](gc-footprint-bottom/scenario.json) | Test a three by three square, bottom edge. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-centre](gc-footprint-centre/scenario.json) | Test a three by three square, centre. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-clean](gc-footprint-clean/scenario.json) | Test a three by five range, centre with no child readers. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-column](gc-footprint-column/scenario.json) | Test one column, middle row. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-corner](gc-footprint-corner/scenario.json) | Test a two by two square, bottom right. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-far](gc-footprint-far/scenario.json) | Test a three by five range, fourth row. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-index](gc-footprint-index/scenario.json) | Test the same centre with INDEX returning the whole range. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-left](gc-footprint-left/scenario.json) | Test a three by three square, left edge. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-near](gc-footprint-near/scenario.json) | Test a three by five range, second row. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-offset](gc-footprint-offset/scenario.json) | Test the same centre with OFFSET returning the whole range. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-readers](gc-footprint-readers/scenario.json) | Test a three by five range, centre with child readers. Change the first source cell from number to text, rebuild, then remove the overlap. | 21 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-right](gc-footprint-right/scenario.json) | Test a three by three square, right edge. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-row](gc-footprint-row/scenario.json) | Test one row, middle column. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-seed](gc-footprint-seed/scenario.json) | Test the reported three by eight shape, fifth row. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-footprint-top](gc-footprint-top/scenario.json) | Test a three by three square, top edge. Change the first source cell from number to text, rebuild, then remove the overlap. | 7 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-diagonal](gc-fringe-diagonal/scenario.json) | Anchor B3 stays outside the source and the source starts one row down and one column to the right. Watch the spill size, child and sum after editing a non-overlapping input. | 14 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-east](gc-fringe-east/scenario.json) | Anchor B3 stays outside the source and the source starts one column to the right. Watch the spill size, child and sum after editing a non-overlapping input. | 14 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-separate](gc-fringe-separate/scenario.json) | Anchor B3 stays outside the source and the source starts just beyond the output. Watch the spill size, child and sum after editing a non-overlapping input. | 0 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-south](gc-fringe-south/scenario.json) | Anchor B3 stays outside the source and the source starts one row below. Watch the spill size, child and sum after editing a non-overlapping input. | 14 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-warm-choose](gc-fringe-warm-choose/scenario.json) | Start with a populated spill, switch to a source containing its anchor via CHOOSE, then switch back twice. | 15 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-warm-direct](gc-fringe-warm-direct/scenario.json) | Start with a populated spill, switch to a source containing its anchor via formula replacement, then switch back twice. | 10 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-warm-if](gc-fringe-warm-if/scenario.json) | Start with a populated spill, switch to a source containing its anchor via IF, then switch back twice. | 15 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-warm-indirect](gc-fringe-warm-indirect/scenario.json) | Start with a populated spill, switch to a source containing its anchor via INDIRECT, then switch back twice. | 15 | 0 |
| [gridcraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-fringe-warm-offset](gc-fringe-warm-offset/scenario.json) | Start with a populated spill, switch to a source containing its anchor via OFFSET, then switch back twice. | 15 | 0 |

### Moving formulas before recalculation

Three batches cover 11 cuts, 12 special pastes and 10 shifts of individual cells or strips. Four workbooks differ.

- [Transposing a dirty chain](creator-transpose-manual/scenario.json) in manual mode leaves F2 and F3 at 4 and 8 in Excel. DNA Calc already has 8 and 16. Calculating F3 alone preserves the difference. Calculating both cells removes it. In the [partial Paste Values control](creator-freeze-partial/excel.json), both engines freeze 18 from a recalculated cell and 11 from its stale dependent.
- Moving one member of an iterative pair changes the low bits. Immediately after [cutting B1 to E2](creator-relocate-cycle/scenario.json), Excel gives C1 as 2.666666030883789 and DNA Calc gives 2.66650390625. [Inserting a cell above B1](creator-shift-cycle/scenario.json) also separates the results. In both cases the difference survives another input edit and disappears when the loop is broken.
- [Inserting above a spill](creator-shift-anchor/scenario.json) succeeds in Excel. DNA Calc refuses the first shift and leaves 30 readings unavailable. All 30 follow from this one operation.

```text
cargo xtask scenario --case creator-transpose-manual --case creator-relocate-cycle --case creator-shift-cycle --case creator-shift-anchor --out target/moved-formulas
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 33 workbooks and 261 states. Of 1,546 formula readings, 1,500 matched and 16 differed. DNA Calc refused 30 readings. A fresh Excel session reproduced all 54 states in 6 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-binary](creator-freeze-binary/scenario.json) | Freeze an intermediate between representable decimals. Subtract the live result and magnify the residual before editing the input. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-child](creator-freeze-child/scenario.json) | Freeze only spill children and then shrink the source until all copied children disappear. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-dirty](creator-freeze-dirty/scenario.json) | Paste a dirty two-stage chain as values before calculation and repeat after calculation. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-in-place](creator-freeze-in-place/scenario.json) | Replace both dirty formulas with their own values in place. Check that later input edits leave them frozen. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-overwrite](creator-freeze-overwrite/scenario.json) | Freeze a result over a formula with a different precedent and check both dependency paths. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-partial](creator-freeze-partial/scenario.json) | Calculate just the first link before freezing both links. Compare the pasted pair with the live chain. | 0 | 0 |
| [Exceljet / How to convert formulas to values](https://exceljet.net/videos/how-to-convert-formulas-to-values) | [creator-freeze-types](creator-freeze-types/scenario.json) | Freeze empty text, an actual blank, an error and a Boolean over existing numbers. Test their types after clearing the source. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-cycle](creator-relocate-cycle/scenario.json) | Move one member of a converging circular pair. Read the consumer before breaking and restoring the loop. | 6 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-dirty](creator-relocate-dirty/scenario.json) | Move a dirty intermediate in manual mode. Calculate its consumer first, then the moved cell. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-indirect](creator-relocate-indirect/scenario.json) | Separate a direct reader from a string address and an OFFSET reader after a move. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-interior](creator-relocate-interior/scenario.json) | Move the middle of a range with its formula. Compare a fixed rectangle, a single reference and a union. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-mixed](creator-relocate-mixed/scenario.json) | Move a formula together with only one of its mixed, absolute and relative inputs. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-name](creator-relocate-name/scenario.json) | Cut the whole area behind a name, then cut just one member back. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-overlap](creator-relocate-overlap/scenario.json) | Slide a chain right by one cell. Compare a reader of the entire block with readers of subsets. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-overwrite](creator-relocate-overwrite/scenario.json) | Overwrite another formula with a live intermediate and edit the two upstream branches separately. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-sheet-block](creator-relocate-sheet-block/scenario.json) | Move the input and its formula to a different sheet while leaving a downstream reader behind. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-sheet-link](creator-relocate-sheet-link/scenario.json) | Move just the formula to another sheet with a conflicting input, then calculate the source sheet first. | 0 | 0 |
| [Exceljet / Move a formula and keep references from changing](https://exceljet.net/articles/29-ways-to-save-time-with-excel-formulas) | [creator-relocate-spill](creator-relocate-spill/scenario.json) | Relocate a spill anchor alone. Compare a spill reference with two individual child addresses through growth and shrinkage. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-anchor](creator-shift-anchor/scenario.json) | Insert above a spill anchor, then contract the spill and delete the gap. Contrast the anchor, an old child and an address string. | 0 | 30 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-cycle](creator-shift-cycle/scenario.json) | Insert into one column of a two-cell circular pair, break the loop, then shift back and restore it. | 6 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-dirty](creator-shift-dirty/scenario.json) | Shift a stale formula away from its input in manual mode. Calculate the downstream reader before the relocated intermediate. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-hole](creator-shift-hole/scenario.json) | Delete a single interior cell upward and reinsert it. Compare a rectangle with a reference to the lost cell. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-intersection](creator-shift-intersection/scenario.json) | Compare the intersection of two areas with an explicit reference to their common cell after a narrow insertion. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-leading](creator-shift-leading/scenario.json) | Insert at a locked endpoint in just one column. Compare the full rectangle, the column and an indirect endpoint. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-name](creator-shift-name/scenario.json) | Insert inside a named column and delete the original first member. Compare a range name and a fixed-size OFFSET. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-sideways](creator-shift-sideways/scenario.json) | Shift part of a row to the right and then left. Check a horizontal range and a column crossing the shift. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-strip](creator-shift-strip/scenario.json) | Insert a strip across two of three columns. Compare a fully covered subrange with the larger sum. | 0 | 0 |
| [Allen Wyatt / Adding Rows without Changing a Cell Reference](https://excelribbon.tips.net/T013926_Adding_Rows_without_Changing_a_Cell_Reference.html) | [creator-shift-unblock](creator-shift-unblock/scenario.json) | Remove a spill obstruction by shifting it down, then shrink and grow the source across the moved obstruction. | 0 | 0 |
| [Journal of Accountancy / Transposition errors in Excel](https://www.journalofaccountancy.com/issues/2012/apr/transpositionerrors/) | [creator-transpose-chain](creator-transpose-chain/scenario.json) | Rotate a block with two dependent columns into a stack of dependent rows. Edit the original and the copy independently. | 0 | 0 |
| [Journal of Accountancy / Transposition errors in Excel](https://www.journalofaccountancy.com/issues/2012/apr/transpositionerrors/) | [creator-transpose-locks](creator-transpose-locks/scenario.json) | Compare the four combinations of row and column locks after transposing a formula row. Read each rewritten formula. | 0 | 0 |
| [Journal of Accountancy / Transposition errors in Excel](https://www.journalofaccountancy.com/issues/2012/apr/transpositionerrors/) | [creator-transpose-manual](creator-transpose-manual/scenario.json) | Transpose a dirty chain in manual mode. Calculate the last copied cell before the first. | 4 | 0 |
| [Journal of Accountancy / Transposition errors in Excel](https://www.journalofaccountancy.com/issues/2012/apr/transpositionerrors/) | [creator-transpose-outside](creator-transpose-outside/scenario.json) | Rotate a reference above the worksheet boundary while preserving an absolute control. | 0 | 0 |
| [Journal of Accountancy / Transposition errors in Excel](https://www.journalofaccountancy.com/issues/2012/apr/transpositionerrors/) | [creator-transpose-sheet](creator-transpose-sheet/scenario.json) | Transpose a local and an explicitly qualified reference to a sheet with different inputs. | 0 | 0 |

### Which name does an edit change?

[Two prices](creator-bind-shadow/scenario.json) gives the workbook and Out sheet separate definitions of `UnitPrice`. Both engines agree until step 3, when an unqualified name edit assigns `=Grid!$A$1*3`. Excel's Grid and Out readers return 8 and 24. DNA Calc returns 24 and 11. After a further input edit and rebuild, the pairs are 6 and 18 versus 18 and 11. See the [Excel recording](creator-bind-shadow/excel.json). The difference is in which readers change, even though the formula text stays the same. This observation is specific to the runner's name edit in this workbook.

All eleven controls match, including [a caller-relative running total](creator-bind-prefix/scenario.json) and [a sheet rename with the same competing definitions](creator-bind-rename-sheet/scenario.json).

```text
cargo xtask scenario --case creator-bind-shadow --out target/price-scope
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `a881cec2d` were compared across 12 workbooks and 92 states. Of 537 formula readings, 513 matched and 20 differed. DNA Calc refused 4 readings. A fresh Excel session reproduced all 92 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-chained](creator-bind-chained/scenario.json) | Use a relative name inside a second named calculation. Retarget the first name without rewriting its readers. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-column](creator-bind-column/scenario.json) | Use fixed row and relative column in a name. Copy across, fill again, then change the middle source. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-diagonal](creator-bind-diagonal/scenario.json) | Both coordinates are relative. Copy the reader independently down and right. Only the diagonal target changes. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-insert](creator-bind-insert/scenario.json) | Insert a row through the readers, copy a reader into the gap, then delete the row above it. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-lambda](creator-bind-lambda/scenario.json) | Pass the relative reference through a named function. Compare a direct reference to the name and one resolved inside the function. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-manual](creator-bind-manual/scenario.json) | Replace a relative name by an absolute one and restore it in manual mode. Calculate one reader before its neighbours. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-offset](creator-bind-offset/scenario.json) | The named reference is one row below the caller. Compare copied readers with their explicit addresses. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-prefix](creator-bind-prefix/scenario.json) | Keep the first endpoint fixed and vary the last row with the caller. Compare a running total and the size of the named range. | 0 | 0 |
| [Ablebits / Scope of a name](https://www.ablebits.com/office-addins-blog/excel-named-range/) | [creator-bind-rename-sheet](creator-bind-rename-sheet/scenario.json) | Rename a sheet whose local price hides the global name. Check the formula text in the referring sheet. | 0 | 0 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-row](creator-bind-row/scenario.json) | Give three readers the same formula. Edit each source row separately and observe which readers move. | 0 | 0 |
| [Ablebits / Scope of a name](https://www.ablebits.com/office-addins-blog/excel-named-range/) | [creator-bind-shadow](creator-bind-shadow/scenario.json) | Define both a global price and a sheet-local price. Compare explicit, unqualified and indirect lookups on two sheets. | 20 | 4 |
| [My Online Training Hub / Relative names](https://www.myonlinetraininghub.com/relative-named-ranges) | [creator-bind-spill](creator-bind-spill/scenario.json) | Compare one dynamic array using a relative name to individual formulas in three rows. Change only the anchor input. | 0 | 0 |

### Calculation model findings from 54 workbooks

Thirty workbooks expose a difference. In 28, at least one calculated
result mismatches. In five, DNA Calc cannot evaluate at least one formula.
Three workbooks exhibit both. The counts below cover 485 states, including
repeated readings of the same cell. All 30 affected workbooks reproduced
their recorded states in a second Excel session.

| Experiment | Workbooks | Affected | Formula readings | Matched | Mismatched | Refused |
|---|---:|---:|---:|---:|---:|---:|
| [What-if tables](#what-if-tables-and-partial-calculation) | 14 | 7 | 1,674 | 1,577 | 69 | 28 |
| [Cross-sheet calculation](#which-sheet-owns-the-pending-calculation) | 12 | 0 | 1,063 | 1,063 | 0 | 0 |
| [Legacy array dependencies](#when-one-array-result-feeds-the-next) | 7 | 6 | 515 | 321 | 36 | 158 |
| [Order of trial inputs](#trial-inputs-that-depend-on-the-substituted-cell) | 12 | 11 | 1,136 | 733 | 403 | 0 |
| [Detecting formulas](#which-cells-contain-formulas) | 9 | 6 | 591 | 414 | 177 | 0 |
| **Total** | **54** | **30** | **4,979** | **4,108** | **685** | **186** |

### Which cells contain formulas?

Enter `=A1:A3*10` in B1:B3 as a legacy array, then repeat in a second
workbook as a dynamic formula in B1. Both engines return 20, 30 and 40
in both workbooks. The following queries distinguish them.

| Query at open | [Excel legacy array](creator-detect-legacy/excel.json) | DNA Calc legacy array | [Dynamic spill](creator-detect-spill/excel.json), both engines |
|---|---|---|---|
| `ISFORMULA(B2)` | TRUE | FALSE | FALSE |
| `FORMULATEXT(B1)` | `{=A1:A3*10}` | `=A1:A3*10` | `=A1:A3*10` |
| `FORMULATEXT(B2)` | `{=A1:A3*10}` | #N/A | #N/A |
| `SUMPRODUCT(--ISFORMULA(B1:B3))` | 3 | 1 | 1 |

[Clearing the array and entering the same expression as a spill](creator-detect-clear/scenario.json)
restores agreement. A [what-if table](creator-detect-table/excel.json)
shows a similar distinction. For a table result Excel reports TRUE and
`{=TABLE(,D5)}`, whereas DNA Calc reports FALSE and #N/A.
These are values returned by functions. The recorded formula texts of the
workbooks themselves match. The [rectangular array](creator-detect-rectangle/scenario.json)
also yields 18 differing spill child readings, counted separately.

```powershell
cargo xtask scenario --case creator-detect-legacy --case creator-detect-spill --case creator-detect-table --out target/detect-formulas
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 9 workbooks and 60 states. Of 591 formula readings, 414 matched and 177 differed. A fresh Excel session reproduced all 60 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Exceljet / FORMULATEXT](https://exceljet.net/functions/formulatext-function) | [creator-detect-address](creator-detect-address/scenario.json) | Pass the middle member through INDEX, OFFSET, a name and INDIRECT. Shift the requested row to the anchor and back. | 39 | 0 |
| [Exceljet / Counting formulas](https://exceljet.net/formulas/count-cells-that-contain-formulas) | [creator-detect-clear](creator-detect-clear/scenario.json) | Remove the entire legacy array and enter the same expression as a spill. Compare the count before and after, then switch to a single value. | 6 | 0 |
| [Exceljet / FORMULATEXT](https://exceljet.net/functions/formulatext-function) | [creator-detect-error](creator-detect-error/scenario.json) | Extend a two-value result into a third cell. Test whether the padding error is still identified as a formula. | 36 | 0 |
| [Exceljet / ISFORMULA](https://exceljet.net/functions/isformula-function) | [creator-detect-individual](creator-detect-individual/scenario.json) | Fill the output with three separate formulas. Replace just the middle one by an equal constant, then restore its formula. | 0 | 0 |
| [Exceljet / ISFORMULA](https://exceljet.net/functions/isformula-function) | [creator-detect-legacy](creator-detect-legacy/scenario.json) | Ask the same two questions of each member of a three-cell legacy array. Compare their sum with the count of formula cells. | 36 | 0 |
| [Exceljet / Counting formulas](https://exceljet.net/formulas/count-cells-that-contain-formulas) | [creator-detect-rectangle](creator-detect-rectangle/scenario.json) | Count a two-by-two array by row and column. Read the lower-right formula and expose the entire ISFORMULA result as an array. | 30 | 0 |
| [Exceljet / ISFORMULA](https://exceljet.net/functions/isformula-function) | [creator-detect-resize](creator-detect-resize/scenario.json) | Shrink and regrow a dynamic result. Leave the individual observers in place as their target cells alternate between empty and populated. | 0 | 0 |
| [Exceljet / ISFORMULA](https://exceljet.net/functions/isformula-function) | [creator-detect-spill](creator-detect-spill/scenario.json) | Use the same expression as a dynamic spill instead of a fixed array. Keep all six individual checks unchanged. | 0 | 0 |
| [Exceljet / FORMULATEXT](https://exceljet.net/functions/formulatext-function) | [creator-detect-table](creator-detect-table/scenario.json) | Test the result cells of a what-if data table, then compare a literal input with a formula producing the same trial value. | 30 | 0 |

### Trial inputs that depend on the substituted cell

Eleven of twelve workbooks differ. In the [smallest comparison](creator-substitute-step/scenario.json),
A1 starts at 10. Each trial cell C2:C4 contains `=A1+1`. D1 echoes A1,
and E1 multiplies it by ten. Although the three trial cells all display
11 after calculation, the [recorded results](creator-substitute-step/excel.json)
show a different progression down column D.

| Trial list | Excel D2:D4 | DNA Calc D2:D4 |
|---|---|---|
| [Three increments](creator-substitute-step/scenario.json) | 11, 12, 13 | 11, 11, 11 |
| [Constant in the middle](creator-substitute-reset/scenario.json) | 11, 50, 51 | 11, 50, 11 |
| [Division by zero in the middle](creator-substitute-errors/scenario.json) | 11, #DIV/0!, #DIV/0! | 11, #DIV/0!, 11 |
| [Separate starting cell](creator-substitute-snapshot/scenario.json) | 11, 11, 11 | 11, 11, 11 |

The results are consistent with Excel evaluating the next trial while
the previous substitution is still in effect. In the matching control
all three trial formulas instead read a separate cell holding 10.

The [two-input test](creator-substitute-grid/excel.json) makes the order
visible. The top row repeatedly adds one to A1, initially 10. The left
column repeatedly adds one to A2, initially 2. The model returns
`100*A1+A2`. At open, DNA Calc returns 1103 in all nine positions.
Excel returns the following grid.

| Row | D | E | F |
|---|---:|---:|---:|
| 2 | 1103 | 1203 | 1303 |
| 3 | 1404 | 1504 | 1604 |
| 4 | 1705 | 1805 | 1905 |

The hundreds increase at every position, including the start of the next
row. The units increase once per row. The [row-only](creator-substitute-row-axis/scenario.json)
and [column-only](creator-substitute-column-axis/scenario.json) cases
separate those effects.

```powershell
cargo xtask scenario --case creator-substitute-step --case creator-substitute-reset --case creator-substitute-snapshot --case creator-substitute-grid --out target/trial-order
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 12 workbooks and 78 states. Of 1,136 formula readings, 733 matched and 403 differed. A fresh Excel session reproduced all 78 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-column-axis](creator-substitute-column-axis/scenario.json) | Only the left trial column depends on its input. Check whether its progression restarts between columns. | 42 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-cross-axis](creator-substitute-cross-axis/scenario.json) | Read the opposite input for both trial axes. Identify whether changes to one input affect the next combination. | 54 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-errors](creator-substitute-errors/scenario.json) | Introduce a division error in the middle trial and test recovery in the following row. Replace the error with a constant. | 18 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-grid](creator-substitute-grid/scenario.json) | Encode both substituted inputs in one number. Make both axes read their own input and follow all nine results. | 54 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-horizontal](creator-substitute-horizontal/scenario.json) | Transpose the repeated increment trials. Check whether a later column sees the preceding trial or the original input. | 30 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-indirect](creator-substitute-indirect/scenario.json) | Make each trial depend on the input through an intermediate cell. Compare the restored intermediate with all three echoes. | 30 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-offset](creator-substitute-offset/scenario.json) | Resolve each trial input with OFFSET. Vary a separate increment without touching the original input. | 35 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-reset](creator-substitute-reset/scenario.json) | Separate two computed trial rows with a constant. This distinguishes the original input from the immediately preceding substitution. | 23 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-reverse](creator-substitute-reverse/scenario.json) | Give each row a different transformation. Swap the outer transformations and keep the middle row fixed. | 33 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-row-axis](creator-substitute-row-axis/scenario.json) | Only the top trial row depends on the input. Compare the first and last columns across three fixed row keys. | 54 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-snapshot](creator-substitute-snapshot/scenario.json) | Use a separate cell equal to the starting input. Compare identical trial formulas that never read the substituted cell. | 0 | 0 |
| [Charles Williams / Substituting input combinations](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-substitute-step](creator-substitute-step/scenario.json) | Repeat the same input-plus-one expression in all three trial cells. Echo the substituted input and its multiple. | 30 | 0 |

### When one array result feeds the next

In [the forward sequence](creator-cse-sequence/scenario.json), B1 is 10 and
A2 through A5 hold 1, 2, 4 and 8. Enter `=B1:B4+A2:A5` as a single legacy
Ctrl+Shift+Enter formula in B2:B5. With iteration off, Excel returns
**11, 13, 17, 25**, matching the separate formulas in column C.
DNA Calc reports missing inputs. The [reverse sequence](creator-cse-sequence-reverse/excel.json)
also works in Excel. DNA Calc refuses it as circular. Microsoft describes
this behaviour as [CSE breakup](https://support.microsoft.com/en-us/excel/dynamic-array-formulas-vs-legacy-cse-array-formulas).
The [two-seed case](creator-cse-lag-two/scenario.json) makes two independent
sequences within a single array.

There is a separate difference even for an array with no such dependency.
In [the whole-array case](creator-cse-whole/excel.json), B1:B4 contains one
legacy formula and both engines sum its results to 140 at open. Excel says
`ISFORMULA(B3)` is TRUE. DNA Calc says FALSE. The same difference appears
in the [row-major case](creator-cse-row-order/scenario.json).

Seven additional trials asked Range.Calculate to calculate only part of a
legacy array. Excel rejected those requests. They are excluded from these
counts and fixtures because the runner requires successful Excel steps.

```powershell
cargo xtask scenario --case creator-cse-sequence --case creator-cse-sequence-reverse --case creator-cse-whole --out target/legacy-sequences
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 7 workbooks and 64 states. Of 515 formula readings, 321 matched and 36 differed. DNA Calc refused 158 readings. A fresh Excel session reproduced all 64 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Peter Bartholomew / Sequence calculations](https://eusprig.org/wp-content/uploads/Bartholomew-EuSpRIG-2019.pdf#page=7) | [creator-cse-lag-two](creator-cse-lag-two/scenario.json) | Read two rows back to produce two independent sequences inside a single legacy array. Edit just one seed. | 0 | 42 |
| [Charles Williams / RangeCalc](https://decisionmodels.com/downloads.htm) | [creator-cse-row-order](creator-cse-row-order/scenario.json) | Use row-major calculation on an entire array and then the individual cells that read it. | 10 | 0 |
| [Peter Bartholomew / Sequence calculations](https://eusprig.org/wp-content/uploads/Bartholomew-EuSpRIG-2019.pdf#page=7) | [creator-cse-sequence](creator-cse-sequence/scenario.json) | Compare an array reading the preceding row of its own output with an explicit four-cell chain. Change an interior increment and the seed. | 7 | 40 |
| [Peter Bartholomew / Sequence calculations](https://eusprig.org/wp-content/uploads/Bartholomew-EuSpRIG-2019.pdf#page=7) | [creator-cse-sequence-manual](creator-cse-sequence-manual/scenario.json) | Change a seed in manual mode. Calculate the whole array first, then the separate chain and its readers. | 7 | 48 |
| [Peter Bartholomew / Sequence calculations](https://eusprig.org/wp-content/uploads/Bartholomew-EuSpRIG-2019.pdf#page=7) | [creator-cse-sequence-reverse](creator-cse-sequence-reverse/scenario.json) | Use the next output row as a precedent. Compare the explicit calculation in reverse order. | 1 | 28 |
| [Charles Williams / RangeCalc](https://decisionmodels.com/downloads.htm) | [creator-cse-whole](creator-cse-whole/scenario.json) | Change the first and last inputs. Calculate B1:B4 and then only the readers, before calculating the full block. | 11 | 0 |
| [gridcraft #1636](https://github.com/storytold/gridcraft/issues/1636) | [other-gc-intersect-entry](other-gc-intersect-entry/scenario.json) | Enter identical text using Formula and Formula2, then switch which column uses implicit intersection. | 0 | 0 |

### Which sheet owns the pending calculation?

All 12 workbooks agree, including 379 readings where DNA Calc kept a
previous value. These are controls for local and cross-sheet calculation
in manual mode. [Calculating the readers first](creator-hold-new-child/scenario.json)
tests whether a not-yet-populated address becomes a dependency after a
remote spill grows. A [branch switch](creator-hold-switch/scenario.json)
compares INDEX, IF, INDIRECT and OFFSET against the same stale inputs.
A [same-value edit](creator-hold-same-number/scenario.json) replaces a
formula without changing its result, then changes only its new precedent.

```powershell
cargo xtask scenario --case creator-hold-new-child --case creator-hold-switch --case creator-hold-same-number --out target/sheet-holds
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 12 workbooks and 166 states. Of 1,063 formula readings, 1,063 matched and 0 differed. A fresh Excel session reproduced all 29 states in 2 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-child-only](creator-hold-child-only/scenario.json) | Calculate only the reader of the future child, then only the producer. Edit the start value before a second pass. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-edit-text](creator-hold-edit-text/scenario.json) | Read a changed formula as both text and value after a precedent edit. Force the model formula and the remote reader in different orders. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-named-branch](creator-hold-named-branch/scenario.json) | Retarget a workbook name while the new precedent is dirty. Compare direct, named and name-as-text readers with a model-side calculation. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-new-child](creator-hold-new-child/scenario.json) | Calculate readers before the spill grows and again after it shrinks. Compare a future child, the spill operator and a fixed range. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-other-sheet-block](creator-hold-other-sheet-block/scenario.json) | Grow a spill into a constant, calculate its observers and then clear the obstacle. Check a second sheet calculation after recovery. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-partial-chain](creator-hold-partial-chain/scenario.json) | Refresh only the head of a backwards chain after its readers have calculated, then refresh the tail and compare readers. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-reader-name](creator-hold-reader-name/scenario.json) | Read a remote spill through a defined name and through the direct reference after both sheets have been calculated separately. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-reader-spill](creator-hold-reader-spill/scenario.json) | Pass the remote spill through a second spill that reverses its order. Compare a reader of the final child with a direct SUM. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-reverse](creator-hold-reverse/scenario.json) | Read a remote chain after a single backwards row-major pass. Compare two sheet calculations with an ordinary calculation. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-same-number](creator-hold-same-number/scenario.json) | Replace a formula with a different expression producing the same number. Change the second input and calculate only the new precedent. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-switch](creator-hold-switch/scenario.json) | Switch to a dirty branch on the remote sheet. Contrast INDEX, IF, INDIRECT and OFFSET when the readers are calculated first. | 0 |
| [Charles Williams / Sheet calculation in manual mode](https://www.decisionmodels.com/calcsecretsg.htm) | [creator-hold-switch-range](creator-hold-switch-range/scenario.json) | Replace the target cell formula while only one reader is current. Compare the result of a single-cell calculation with the sheet result. | 0 |

### What-if tables and partial calculation

The [one-cell test](creator-trial-one-cell/scenario.json) starts with a table
of `input * 10 + 1`. In manual mode change the multiplier from 10 to 6.
Ask Excel to calculate D3, the result for input 2. At step 3 Excel still
shows 21 and DNA Calc shows 13. At step 5, after calculating the entire
table body, the [Excel readings](creator-trial-one-cell/excel.json) are
11, 21 and 41. DNA Calc gives 7, 13 and 25. An ordinary calculation
brings the two back into agreement. [Changing a trial value](creator-trial-one-output/scenario.json)
instead of the multiplier also exposes the difference.

A second discrepancy occurs [before any edits](creator-trial-trial-formula/excel.json).
A1 is 3 and the trial list is calculated from A1 minus one, A1 itself
and A1 plus one. A second output echoes the substituted input. It shows
2, 2, 3 in Excel and 2, 3, 4 in DNA Calc. The first output sums to 73
versus 93. The [computed input control](creator-trial-input-formula/scenario.json)
puts a formula in the input cell and constants in the list. It matches.

Six workbooks have mismatched results. A seventh, the
[linked tables case](creator-trial-linked/scenario.json), records 28 refusals
because a substitution reaches another table. Those are counted separately
from disagreements about a calculated value.

```powershell
cargo xtask scenario --case creator-trial-one-cell --case creator-trial-trial-formula --case creator-trial-input-formula --out target/table-trials
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 14 workbooks and 117 states. Of 1,674 formula readings, 1,577 matched and 69 differed. DNA Calc refused 28 readings. A fresh Excel session reproduced all 79 states in 9 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Mismatches | Refusals |
|---|---|---|---:|---:|
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-array](creator-trial-array/scenario.json) | Vary the length of a dynamic array. Compare its sum and terminal element during trials and the restored spill after changes. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-blank-source](creator-trial-blank-source/scenario.json) | Start with a genuinely blank model input. Distinguish restoring a blank from leaving zero after the trial. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-header](creator-trial-header/scenario.json) | Change the output definition while everything is manual. Compare recalculating the header with calculating the range including headers. | 3 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-indirect](creator-trial-indirect/scenario.json) | Use a trial number to build a different INDIRECT address for each result. Edit a cell read only under substitution. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-input-formula](creator-trial-input-formula/scenario.json) | Use a computed input instead of a constant. Update its precedent and check that the real formula survives the substitutions. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-input-kind](creator-trial-input-kind/scenario.json) | Pass an empty cell, text, a logical value and a formula returning empty text. Record the type as a second output. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-linked](creator-trial-linked/scenario.json) | Make another table read an earlier table result. Only the second table substitutes the multiplier. Check both after an edit and rebuild. | 0 | 28 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-one-cell](creator-trial-one-cell/scenario.json) | Change the model multiplier in manual mode. Calculate one output, then one complete trial row and finally the entire result area. | 11 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-one-output](creator-trial-one-output/scenario.json) | Change a trial value and calculate one result column at a time. The second output echoes the trial input. | 7 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-only-results](creator-trial-only-results/scenario.json) | Calculate the table body while its two headers and the model are stale. Observe the real input and a dependent outside the table. | 9 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-selector](creator-trial-selector/scenario.json) | Select a different precedent in each trial, edit the currently inactive one, then switch the real branch. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-spill-element](creator-trial-spill-element/scenario.json) | Read the third child position of a spill that exists only on some trials. Also read its length from a separate header. | 0 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-trial-formula](creator-trial-trial-formula/scenario.json) | Derive each trial value from the original input. Check that changing the original does not keep the previous trial list. | 30 | 0 |
| [Charles Williams / What-if tables](https://fastexcel.wordpress.com/2015/12/16/excel-what-if-data-tables-faster-calculation-with-vba/) | [creator-trial-two-models](creator-trial-two-models/scenario.json) | Give two separate tables the same input. Calculate the first body alone, then the second. Compare totals after a sheet calculation. | 9 | 0 |

### Findings from 57 workbooks

Two new differences appeared in 11 workbooks. The other 46 are controls.
Across 464 workbook states, 3,471 of 3,746 formula readings matched. All
11 workbooks with differences reproduced in fresh Excel sessions. Each
reading counts once per cell and state, so the 275 differences include
repeated results and dependent cells.

| Experiment | Workbooks | Workbooks with differences | Formula readings | Different formula readings |
|---|---:|---:|---:|---:|
| [Named references across worksheets](#named-references-across-worksheets) | 12 | 3 | 574 | 39 |
| [Duplicate table headings](#duplicate-table-headings) | 21 | 8 | 1,183 | 236 |
| [Text comparisons](#text-comparisons-and-number-formats) | 12 | 0 | 1,207 | 0 |
| [Number formats](#text-comparisons-and-number-formats) | 12 | 0 | 782 | 0 |

### Text comparisons and number formats

The [combining character](other-hf-text-composed/scenario.json) and
[invisible character](other-hf-text-invisible/scenario.json) tests compare
equality, ordering, EXACT, case changes, searches and counts. Some edits
pass through a distinct ASCII value. The Excel recorder can omit a change
between different Unicode spellings when comparing adjacent states, even
though the full state digests differ. The intermediate edit makes both
spellings observable. Only recordings that passed the digest check are here.

The [fraction](creator-format-denominator/scenario.json) and
[elapsed time](creator-format-elapsed/scenario.json) tests check both
the output of TEXT and its length. The [language case](creator-format-locale/excel.json)
uses English, German and French formats for the same date serial. These
tests compare values returned by formulas. They do not measure how the
worksheet renders a cell at a particular column width.

```powershell
cargo xtask scenario --case other-hf-text-composed --case creator-text-mask --case creator-format-denominator --case creator-format-locale --out target/text-and-formats
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 24 workbooks and 219 states. Of 1,989 formula readings, 1,989 matched and 0 differed. A fresh Excel session reproduced all 72 states in 7 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-clock](creator-format-clock/scenario.json) | Compare 12-hour tokens with elapsed hours, and distinguish minute from month tokens in one string. | 0 |
| [Excel Off The Grid / Fraction display](https://exceloffthegrid.com/how-to-display-fractions-in-excel/) | [creator-format-closest](creator-format-closest/scenario.json) | Change the number of available denominator digits. Include an exact half and small positive and negative values. | 0 |
| [Exceljet / Custom formats](https://exceljet.net/articles/custom-number-formats) | [creator-format-condition](creator-format-condition/scenario.json) | Probe both sides of a format threshold and a negative section that supplies its own sign. | 0 |
| [Excel Off The Grid / Fraction display](https://exceloffthegrid.com/how-to-display-fractions-in-excel/) | [creator-format-denominator](creator-format-denominator/scenario.json) | Compare reduced and fixed denominators. Cross a half unit in sixteenths and carry a rounded fraction into the whole part. | 0 |
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-elapsed](creator-format-elapsed/scenario.json) | Compare elapsed and clock time around midnight. Include a negative duration and fractions of a second. | 0 |
| [Exceljet / Custom formats](https://exceljet.net/articles/custom-number-formats) | [creator-format-exponent](creator-format-exponent/scenario.json) | Compare scientific and engineering exponents when rounding crosses a power of ten. | 0 |
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-general](creator-format-general/scenario.json) | Compare General conversion against explicit decimal and scientific patterns at tiny and large magnitudes. | 0 |
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-locale](creator-format-locale/scenario.json) | Request language-specific month and weekday names on the same underlying serial. Compare with an unqualified format. | 0 |
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-march](creator-format-march/scenario.json) | Format the dates around the fictitious leap day of 1900. Check weekday, month initial and a combined time. | 0 |
| [Exceljet / TEXT](https://exceljet.net/functions/text-function) | [creator-format-padding](creator-format-padding/scenario.json) | Measure spaces produced by optional digit positions, a width placeholder and a fill character. | 0 |
| [Exceljet / Custom formats](https://exceljet.net/articles/custom-number-formats) | [creator-format-scaled](creator-format-scaled/scenario.json) | Round across thousand and million boundaries with scaling commas, grouping and literal suffixes. | 0 |
| [Exceljet / Custom formats](https://exceljet.net/articles/custom-number-formats) | [creator-format-sign](creator-format-sign/scenario.json) | Select a positive, negative or zero section before and after a nonzero number rounds to zero. | 0 |
| [Exceljet / CLEAN](https://exceljet.net/functions/clean-function) | [creator-text-clean](creator-text-clean/scenario.json) | Insert one control or space character between two words. Compare CLEAN, TRIM, EXACT and the lengths. | 0 |
| [Exceljet / Case-sensitive counts](https://exceljet.net/formulas/count-cells-equal-to-case-sensitive) | [creator-text-count](creator-text-count/scenario.json) | Identify the matched rows by summing powers of two. Compare ordinary equality, COUNTIF and EXACT. | 0 |
| [Exceljet / Case-sensitive lookup](https://exceljet.net/formulas/case-sensitive-lookup) | [creator-text-lookup](creator-text-lookup/scenario.json) | Search for both spellings of A with a ring, then vary the width. Compare exact matching, default lookup and reverse search. | 0 |
| [Exceljet / COUNTIF wildcards](https://exceljet.net/functions/countif-function) | [creator-text-mask](creator-text-mask/scenario.json) | Count question marks against a supplementary character, a variation selector, a combining accent and a skin tone modifier. | 0 |
| [Exceljet / Case-sensitive lookup](https://exceljet.net/formulas/case-sensitive-lookup) | [creator-text-sort](creator-text-sort/scenario.json) | Sort paired identifiers by their displayed key. Read back the original row numbers and compare the first matching key. | 0 |
| [Exceljet / COUNTIF wildcards](https://exceljet.net/functions/countif-function) | [creator-text-tilde](creator-text-tilde/scenario.json) | Compare a trailing tilde with an escaped tilde before a wildcard. Match both a literal star and an ordinary letter. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-composed](other-hf-text-composed/scenario.json) | Compare composed accents with combining sequences, separating equivalent spellings with an ASCII edit so the capture records both changes. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-dotted](other-hf-text-dotted/scenario.json) | Separate dotted and dotless i in both directions. Repeat with the combining dot above. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-invisible](other-hf-text-invisible/scenario.json) | Insert a soft hyphen, zero-width space, word joiner or nonbreaking space into one side of an equality. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-ligature](other-hf-text-ligature/scenario.json) | Test whether a one-character ligature is equal to, or found inside, its expanded spelling. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-sigma](other-hf-text-sigma/scenario.json) | Test final and medial sigma in isolation and at the end of a word. Compare the normalised text with the original inputs. | 0 |
| [hyperformula #58](https://github.com/handsontable/hyperformula/issues/58) | [other-hf-text-width](other-hf-text-width/scenario.json) | Compare full-width letters and digits to ASCII, then half-width and full-width katakana. | 0 |

### Duplicate table headings

Eight workbooks differ. The [earlier column case](creator-header-earlier/scenario.json)
starts with headings Item, Cost and Tax. The Cost values sum to 9 and
the Tax values to 60. Rename Cost to Tax. Excel assigns the suffix to
the column on the right. DNA Calc assigns it to the column just edited.

| After the rename | Excel | DNA Calc |
|---|---|---|
| B1 and C1 | Tax, Tax2 | Tax2, Tax |
| Original Cost formula after rewriting | `=SUM(Stock[Tax])` | `=SUM(Stock[Tax2])` |
| Value of that formula | 9 | 9 |
| `=SUM(INDIRECT("Stock[Tax]"))` | 9 | 60 |
| `=SUM(INDIRECT("Stock[Tax2]"))` | 60 | 9 |

The [Excel readings](creator-header-earlier/excel.json) show why comparing
only the original sums misses this. The direct formulas follow the same data,
but the text lookups select opposite columns. The [reverse edit](creator-header-later/scenario.json)
matches. There are also 94 differences in constants and 163 in formula text,
counted separately from formula results.

```powershell
cargo xtask scenario --case creator-header-earlier --case creator-header-later --case creator-header-suffix --out target/duplicate-headings
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 21 workbooks and 155 states. Of 1,183 formula readings, 947 matched and 236 differed. A fresh Excel session reproduced all 73 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-at](creator-header-at/scenario.json) | Replace Cost with a leading at sign. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-brackets](creator-header-brackets/scenario.json) | Replace Cost with both square brackets. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-case](creator-header-case/scenario.json) | Change only case, then try the same spelling in another column. Compare the formula spelling with the header value. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-casefold](creator-header-casefold/scenario.json) | Create a collision with a different spelling of the same label. Compare the retained case and the suffix. | 36 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-clear](creator-header-clear/scenario.json) | Clear a header, type a replacement and clear it again. Check automatic header generation and formulas reading that column. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-duplicate](creator-header-duplicate/scenario.json) | Reuse a neighbouring header, then reuse the old name on a different column. Track both column totals and the generated label. | 21 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-earlier](creator-header-earlier/scenario.json) | Give B the heading already held by C. Compare direct references with text lookups of the old and new labels. | 36 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-escape](creator-header-escape/scenario.json) | Use a heading with a reserved character twice. Compare formula spelling with the new header names. | 30 |
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-keyword](creator-header-keyword/scenario.json) | Replace Cost with the reserved data selector. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-later](creator-header-later/scenario.json) | Reverse the direction. Give C the existing B heading and follow both columns by address and text. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-manual](creator-header-manual/scenario.json) | Rename while calculation is manual. Compare formula text and value after recalculating only the readers. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-nonadjacent](creator-header-nonadjacent/scenario.json) | Reuse the last heading in the first column with one unrelated column in between. | 24 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-occupied](creator-header-occupied/scenario.json) | Create duplicate names successively from right to left, then free the original heading and reuse it. | 32 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-pending](creator-header-pending/scenario.json) | Trigger the collision in manual mode. Calculate only INDIRECT readers, then calculate the sheet. | 27 |
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-pound](creator-header-pound/scenario.json) | Replace Cost with a leading number sign. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-quote](creator-header-quote/scenario.json) | Replace Cost with an apostrophe. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Microsoft / Structured references](https://support.microsoft.com/en-gb/excel/using-structured-references-with-excel-tables) | [creator-header-range](creator-header-range/scenario.json) | Replace Cost with a colon inside the column label. Read back the generated formula, edit a value and return to the original label. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-shrink](creator-header-shrink/scenario.json) | Remove the final column from the table and expand over it again. Observe whether the former endpoint returns. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-sort](creator-header-sort/scenario.json) | Sort the data, rename one column to include a space, then reverse the ordering. Track both a spill of the headers and a computed sort key. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-span](creator-header-span/scenario.json) | Insert a column inside a two-column reference and populate its new header and data, then delete the first endpoint. | 0 |
| [Exceljet / Table headers](https://exceljet.net/videos/structured-reference-syntax-examples) | [creator-header-suffix](creator-header-suffix/scenario.json) | A third column already uses Tax2 when the first duplicate appears. Identify which column receives the next suffix. | 30 |

### Named references across worksheets

The three cases using a defined name differ. In the
[named span](creator-span-named/scenario.json), North, East and South
hold 1, 2 and 4 in B2. Both engines return 7 for `SUM(North:South!B2)`.
Define RegionData as `=North:South!$B$2`. Excel returns 7, 3 and 3 for
SUM, SHEETS and COUNT of RegionData. DNA Calc returns `#REF!`, `#REF!`
and 0. Moving West into the span raises Excel's sum to 15.

[Changing the name](creator-span-retarget/excel.json) to a reference
to East alone restores agreement. Widening it to East through West
brings back the difference. [Deleting sheets](creator-span-contract/excel.json)
until only North remains also restores agreement. The other nine cases
match, including row edits on individual sheets and reusing a sheet name.

```powershell
cargo xtask scenario --case creator-span-named --case creator-span-retarget --case creator-span-contract --out target/named-spans
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 12 workbooks and 90 states. Of 574 formula readings, 535 matched and 39 differed. A fresh Excel session reproduced all 90 states in 12 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [Exceljet / Sum across worksheets](https://exceljet.net/formulas/sum-across-multiple-worksheets) | [creator-span-columns](creator-span-columns/scenario.json) | Delete the referenced column on an interior sheet, then restore the column and reuse the same address. | 0 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-contract](creator-span-contract/scenario.json) | Reduce a named and literal span to a single sheet, then insert a new neighbour. | 6 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-insert](creator-span-insert/scenario.json) | Insert a new member and fill it. Add another sheet before the span and delete the first insertion. | 0 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-manual](creator-span-manual/scenario.json) | Change only sheet positions in manual mode. Recalculate the summary sheet, then the entire workbook. | 0 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-named](creator-span-named/scenario.json) | Compare a defined span and a literal span as the membership changes and the original left endpoint is removed. | 15 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-position](creator-span-position/scenario.json) | Move a sheet in and another out. Compare the numeric span with both the sheet count and the position of the last member. | 0 |
| [Exceljet / Sum across worksheets](https://exceljet.net/formulas/sum-across-multiple-worksheets) | [creator-span-quoted](creator-span-quoted/scenario.json) | Rename both endpoints with spaces or an apostrophe. Read the rewritten formula directly, then reverse the changes. | 0 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-recreate](creator-span-recreate/scenario.json) | Rename the endpoint and reuse its old name for a different worksheet. Compare SHEET with a literal and with a reference. | 0 |
| [Exceljet / SHEETS](https://exceljet.net/functions/sheets-function) | [creator-span-retarget](creator-span-retarget/scenario.json) | Replace a named span by a single sheet, then widen it. Delete a sheet only in the wider span. | 18 |
| [Exceljet / Sum across worksheets](https://exceljet.net/formulas/sum-across-multiple-worksheets) | [creator-span-rows-first](creator-span-rows-first/scenario.json) | Insert a row on North only. Compare one 3-D cell, a two-row span and explicit per-sheet references after filling the gap. | 0 |
| [Exceljet / Sum across worksheets](https://exceljet.net/formulas/sum-across-multiple-worksheets) | [creator-span-rows-interior](creator-span-rows-interior/scenario.json) | Insert a row on East only. Compare one 3-D cell, a two-row span and explicit per-sheet references after filling the gap. | 0 |
| [Exceljet / Sum across worksheets](https://exceljet.net/formulas/sum-across-multiple-worksheets) | [creator-span-rows-last](creator-span-rows-last/scenario.json) | Insert a row on South only. Compare one 3-D cell, a two-row span and explicit per-sheet references after filling the gap. | 0 |

### Four rounds on conditional formulas and cycles

Across these four rounds, 38 of 56 workbooks differed. The comparison
covered 505 states and 2,246 formula readings. There were 565 differing
formula readings and 58 differing spill child readings. Repeated states
and dependent cells count separately. No formula was refused.

| Experiment | Workbooks | Workbooks with differences | Different formula readings | Different spill children |
|---|---:|---:|---:|---:|
| [Calculating part of a cycle](#calculating-part-of-a-cycle) | 10 | 7 | 133 | 0 |
| [Cancellation and interest](#cancellation-inside-scan-and-reduce) | 18 | 5 | 82 | 40 |
| [Subtotals](#subtotals-inside-names-and-spills) | 14 | 12 | 177 | 18 |
| [Excluded rows](#excluded-rows-and-indirect-dependencies) | 14 | 14 | 173 | 0 |

### Calculating part of a cycle

The [interest example](other-ic-interest-partial/scenario.json) reduces to
two integers. Set A1 to 0, B1 to `=IF(A1,B2+1,0)`, B2 to `=B1+1` and C1
to `=B1+B2`. Allow one iteration. Switch to manual calculation and set A1
to 1. B1 and B2 still hold 0 and 1. Now vary only the range and method
of calculation. Each row below starts from the same initial state.

| Three requests, followed by calculating C1 | Excel B1, B2, C1 | DNA Calc B1, B2, C1 |
|---|---|---|
| [Calculate B1, then B2, then B1](other-ic-range-alternate/excel.json) | 4, 3, 7 | 0, 1, 1 |
| [Calculate B1:B2 three times](other-ic-range-combined/excel.json) | 0, 1, 1 | 0, 1, 1 |
| [Three row-major passes over B1:B2](other-ic-range-row-major/excel.json) | 6, 7, 13 | 6, 7, 13 |

The first difference is already present on the first request for B1.
Excel returns 2 using the existing B2 value of 1. DNA Calc keeps 0.
The [convergent loop](other-ic-range-convergent/scenario.json) shows
the same first difference with a limit of 20 iterations.

```powershell
cargo xtask scenario --case other-ic-range-alternate --case other-ic-range-combined --case other-ic-range-row-major --out target/cycle-ranges
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 10 workbooks and 116 states. Of 361 formula readings, 228 matched and 133 differed. A fresh Excel session reproduced all 116 states in 10 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-alternate](other-ic-range-alternate/scenario.json) | Reduce the balance loop to alternating integer increments. Calculate one member at a time and finally its sum. | 20 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-combined](other-ic-range-combined/scenario.json) | Calculate both members together three times. Use the same seed and observer as in the alternating case. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-convergent](other-ic-range-convergent/scenario.json) | Allow up to 20 iterations in a converging loop. Test whether calculating just one member still uses its current partner. | 11 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-horizontal](other-ic-range-horizontal/scenario.json) | Place the members side by side and switch the direction of the first dependency. | 20 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-observer](other-ic-range-observer/scenario.json) | Include a reader in the calculated range, leaving the other member outside. Calculate the second member, then the reader by itself. | 23 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-open](other-ic-range-open/scenario.json) | Use the same pair of calculations with no feedback. Change the seed after calculating only the first cell. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-repeat](other-ic-range-repeat/scenario.json) | Recalculate the same member twice without changing its partner, then update the partner and try again. | 20 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-reset](other-ic-range-reset/scenario.json) | Break the loop after calculating one member, re-establish the initial values and repeat the first calculation. | 5 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-row-major](other-ic-range-row-major/scenario.json) | Compare three row-major passes with ordinary range calculation. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-range-three](other-ic-range-three/scenario.json) | Follow two edges before returning to the first cell. Read the sum after each pass through the three-cell cycle. | 34 |

### Cancellation inside SCAN and REDUCE

Five workbooks differ. Four isolate how the callback handles cancellation.
In [the four-term example](gist-cancel-tail/scenario.json), start with
`10^15`, add `0.125`, subtract the initial amount, then add `4`.
The last addition makes the difference visible at the end of the range.
At open the input cells and the separate worksheet additions agree.

| Callback | Excel third SCAN value | DNA Calc third SCAN value | Excel final REDUCE | DNA Calc final REDUCE |
|---|---:|---:|---:|---:|
| [`u+v`](gist-cancel-tail/excel.json) | 0 | 0.125 | 4 | 4.125 |
| [`(u+v)*1`](gist-cancel-wrapped/excel.json) | 0.125 | 0.125 | 4.125 | 4.125 |
| [`LET(tmp,u+v,tmp)`](gist-cancel-let/excel.json) | 0.125 | 0.125 | 4.125 | 4.125 |
| [`SUM(u,v)`](gist-cancel-sum/excel.json) | 0 | 0 | 4 | 4 |

The final binary64 values are `4010000000000000` and `4010800000000000`
for 4 and 4.125 respectively. These examples distinguish the effect of
the expression surrounding the addition from the order of the inputs.

The [interest calculation](other-ic-interest-partial/scenario.json)
reveals a separate difference. With manual calculation and one iteration
allowed, calculate the charge in B2 and then just the balance in B1.
At steps 4 and 5 Excel has 125 in B1 and DNA Calc has 100. An ordinary
calculation at step 6 restores agreement. The 40 differing spill child
readings in this batch come from the cancellation tests.

```powershell
cargo xtask scenario --case gist-cancel-tail --case gist-cancel-wrapped --case gist-cancel-sum --case other-ic-interest-partial --out target/cancellation-and-interest
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `6232e37c4` were compared across 18 workbooks and 157 states. Of 1,006 formula readings, 924 matched and 82 differed. A fresh Excel session reproduced all 157 states in 18 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-branch](gist-cancel-branch/scenario.json) | Return the running sum through the selected branch of IF. | 0 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-error](gist-cancel-error/scenario.json) | Return the running sum through IFERROR. None of the inputs is an error. | 0 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-let](gist-cancel-let/scenario.json) | Bind the sum to a local name before returning it. | 0 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-named](gist-cancel-named/scenario.json) | Use a named two-argument LAMBDA as the callback, then change its definition to SUM with identical arguments. | 20 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-reseed](gist-cancel-reseed/scenario.json) | Use the large opening balance as the seed. Supply the cancelling term as a formula in the range, then remove and re-enter it. | 28 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-subtract](gist-cancel-subtract/scenario.json) | Express addition as subtraction of a negated input. | 16 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-sum](gist-cancel-sum/scenario.json) | Use a two-argument SUM inside both functions as a control for ordinary addition. | 0 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-tail](gist-cancel-tail/scenario.json) | Continue adding after cancellation and read the intermediate spill child independently. | 16 |
| [mcerignoni / SCAN accumulation](https://gist.github.com/mcerignoni/ddc47b7dedb542c7e7fcb8906ac56ff5) | [gist-cancel-wrapped](gist-cancel-wrapped/scenario.json) | Put an identity multiplication outside the addition to distinguish the final expression from an intermediate operation. | 0 |
| [CHatmaker / Average balance interest](https://gist.github.com/CHatmaker/472f65269519a0937b03f741e9271334) | [gist-interest-name](gist-interest-name/scenario.json) | Express the interest through a workbook name that reads the closing balance. Compare the named and explicit charge. | 0 |
| [CHatmaker / Average balance interest](https://gist.github.com/CHatmaker/472f65269519a0937b03f741e9271334) | [gist-interest-round](gist-interest-round/scenario.json) | Round the charge to cents within the loop and compare the residual after changing the rate. | 0 |
| [CHatmaker / Average balance interest](https://gist.github.com/CHatmaker/472f65269519a0937b03f741e9271334) | [gist-interest-single](gist-interest-single/scenario.json) | Collapse interest and closing balance into one formula. Use a separate formula to observe the implied charge. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-control](other-ic-interest-control/scenario.json) | Allow convergence with a small tolerance. Compare the closing balance and two residuals against the single iteration case. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-limit](other-ic-interest-limit/scenario.json) | Change the iteration limit while a loop is active, then reopen the seed branch and close it again. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-once](other-ic-interest-once/scenario.json) | Close a seeded two-cell loop. Allow one iteration and observe the reported interest and the residual after each calculation. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-partial](other-ic-interest-partial/scenario.json) | Calculate interest alone, then the balance and finally the entire loop under manual calculation. | 2 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-reverse](other-ic-interest-reverse/scenario.json) | Put the interest above the balance, reversing cell order without changing the equations. | 0 |
| [IronCalc #1465](https://github.com/ironcalc/IronCalc/issues/1465) | [other-ic-interest-threshold](other-ic-interest-threshold/scenario.json) | Set the change threshold just at an exact first adjustment, then move to either side and reset the seed. | 0 |

### Subtotals inside names and spills

Twelve workbooks differ. The two matching controls put a name on the
[input range](creator-nest-argument/scenario.json) or
[a reference to a subtotal cell](creator-nest-reference/scenario.json).
Naming the calculation itself changes the result. In the
[single-cell case](creator-nest-single/excel.json) Excel returns 6 for
the outer subtotal and DNA Calc returns 0.

The [spill case](creator-nest-spill/scenario.json) reverses the direction
of the difference. BYROW returns the three subtotals 2, 4 and 8. An outer
`SUBTOTAL(9,B2:B3)` reads only the spill children. Excel returns 0 and
DNA Calc returns 12. The full range and the spill reference give the same
discrepancy. Replacing the producer with a plain reference restores agreement.

The [FILTER case](creator-nest-filter/excel.json) starts with 3 rows in
Excel and 2 in DNA Calc. The first value is 2 in both. Checking just that
value would miss the change in shape. There are 18 differing spill child
readings across this batch, counted separately from formula readings.

```powershell
cargo xtask scenario --case creator-nest-single --case creator-nest-spill --case creator-nest-filter --out target/subtotal-boundaries
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `54fcf9c37` were compared across 14 workbooks and 102 states. Of 452 formula readings, 275 matched and 177 differed. A fresh Excel session reproduced all 102 states in 14 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [Exceljet / AGGREGATE options](https://exceljet.net/functions/aggregate-function) | [creator-nest-agg-only](creator-nest-agg-only/scenario.json) | Wrap the inner AGGREGATE in a name and compare it with SUM. Switch outer options between excluding and including nested results. | 6 |
| [Exceljet / AGGREGATE options](https://exceljet.net/functions/aggregate-function) | [creator-nest-agg-ranking](creator-nest-agg-ranking/scenario.json) | Use a named subtotal as the largest observation. Compare ranking a reference with ranking a computed array. | 12 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-argument](creator-nest-argument/scenario.json) | Keep SUBTOTAL in the cell and put only the input range behind a name. This is the converse of naming the calculation. | 0 |
| [Excel Off The Grid / BYROW with SUBTOTAL](https://exceloffthegrid.com/slicers-with-pivotby/) | [creator-nest-byrow](creator-nest-byrow/scenario.json) | Pass a name and a direct subtotal through BYROW. Change one to a plain value, then exchange their positions. | 20 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-dead-branch](creator-nest-dead-branch/scenario.json) | A name containing a subtotal is in an unchosen branch. Toggle the branch while keeping the result constant. | 14 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-delete](creator-nest-delete/scenario.json) | Delete and restore a name. Distinguish a missing name error from a subtotal that is skipped. | 10 |
| [Excel Off The Grid / BYROW with SUBTOTAL](https://exceloffthegrid.com/slicers-with-pivotby/) | [creator-nest-filter](creator-nest-filter/scenario.json) | Use BYROW to generate a FILTER mask. Watch both the selected values and the resulting spill extent. | 21 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-function-cell](creator-nest-function-cell/scenario.json) | Select the inner function by cell. Switch between maximum, count, product and average while the name stays fixed. | 16 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-manual](creator-nest-manual/scenario.json) | Calculate a dependent first, then its named source and finally both in manual mode. | 18 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-move](creator-nest-move/scenario.json) | Insert and delete rows through the named input, keeping the outer subtotal below the range. | 7 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-reference](creator-nest-reference/scenario.json) | Name a reference to a separate subtotal cell. Compare a direct cell alias and a named alias. | 0 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-single](creator-nest-single/scenario.json) | Read only the named subtotal through SUBTOTAL and SUM. Change the outer function without changing the input. | 7 |
| [Excel Off The Grid / BYROW with SUBTOTAL](https://exceloffthegrid.com/slicers-with-pivotby/) | [creator-nest-spill](creator-nest-spill/scenario.json) | Spill a single BYROW formula that calls SUBTOTAL down three rows and measure the anchor and its children separately. | 18 |
| [Ablebits / Nested SUBTOTAL](https://www.ablebits.com/office-addins-blog/excel-subtotal-function/) | [creator-nest-variance](creator-nest-variance/scenario.json) | Compare sample and population moments with a named inner subtotal. Include a direct STDEV control. | 28 |

### Excluded rows and indirect dependencies

All 14 workbooks differ. In the [indirect cycle](other-ep-exclude-transitive/scenario.json),
E1 sums three selected values. The excluded B1 is `=E1+10`. Change B4 from
2 to 11. Excel updates E1 from 15 to 24 and B1 from 25 to 34. DNA Calc
keeps 15 and 25. The [Excel readings](other-ep-exclude-transitive/excel.json)
show the changes at step 1. The sum itself sits outside the ranges it reads.

The result range can also be entirely separate. In the
[second criterion test](other-ep-criterion-self-sumifs/scenario.json),
SUMIFS reads values from column E and lives in B1. An earlier criterion
always excludes row 1. After B4 changes from 2 to 7, Excel gives 110
and DNA Calc keeps 50. The shorter control gives 110 in both.

```powershell
cargo xtask scenario --case other-ep-exclude-transitive --case other-ep-criterion-self-sumifs --out target/excluded-rows
```

Excel for Windows 16.0.20729.20116 and DNA Calc at `54fcf9c37` were compared across 14 workbooks and 130 states. Of 427 formula readings, 254 matched and 173 differed. A fresh Excel session reproduced all 130 states in 14 workbooks, including every case with a difference.

| Source | Workbook | Experiment | Different formula readings |
|---|---|---|---:|
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-count-self-manual](other-ep-count-self-manual/scenario.json) | Calculate the formula, then its readers and then the sheet after an edit in manual mode. | 7 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-count-self-number](other-ep-count-self-number/scenario.json) | Use a numeric threshold and a vertical range to remove empty strings and horizontal layout from the example. | 16 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-count-self-third](other-ep-count-self-third/scenario.json) | Move the self-containing test into third place. Separate a preceding always-true test from the excluding test. | 12 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-criterion-self-averageifs](other-ep-criterion-self-averageifs/scenario.json) | Put AVERAGEIFS inside a later criterion range while keeping the numeric result range separate. The first criterion always excludes the formula. | 14 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-criterion-self-sumifs](other-ep-criterion-self-sumifs/scenario.json) | Put SUMIFS inside a later criterion range while keeping the numeric result range separate. The first criterion always excludes the formula. | 14 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-anchor](other-ep-exclude-anchor/scenario.json) | Give SUMIF only the top left result cell. Its implied range includes the formula itself. Compare the bounded result. | 16 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-grid](other-ep-exclude-grid/scenario.json) | Place SUMIF in a corner of a two-dimensional result range. Only the first position is excluded. | 6 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-indirect](other-ep-exclude-indirect/scenario.json) | Resolve the result range at calculation time. Switch from a separate zero to the formula row and back without selecting the row. | 4 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-insert](other-ep-exclude-insert/scenario.json) | Insert and later delete a qualifying row inside the potential cycle. Compare the shorter range as both addresses move. | 10 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-maxifs](other-ep-exclude-maxifs/scenario.json) | Extend the exclusion test to MAXIFS. Change both extremes, then exclude all rows and restore one. D1 omits the formula row. | 10 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-minifs](other-ep-exclude-minifs/scenario.json) | Extend the exclusion test to MINIFS. Change both extremes, then exclude all rows and restore one. D1 omits the formula row. | 18 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-named](other-ep-exclude-named/scenario.json) | Pass the result range through a defined name. Keep the criterion range explicit. | 16 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-range](other-ep-exclude-range/scenario.json) | Compare a targeted calculation with ordinary calculation and row order. Edit the same precedent again before returning to automatic mode. | 6 |
| [EPPlus #635](https://github.com/EPPlusSoftware/EPPlus/issues/635) | [other-ep-exclude-transitive](other-ep-exclude-transitive/scenario.json) | Put a reader of the total in the excluded row. The sum lives outside the range but the two cells form a potential cycle. | 24 |

## Names and conditional counts

The [48 workbooks from 20 sources](#sources-for-the-48-new-workbooks) cover
413 states. Excel for Windows 16.0.20729.20116 (en-ZA) supplied the readings.
DNA Calc built from `54fcf9c37` matched 1,972 of 2,059 formula observations.
The **87 differences** are repeated readings across seven workbooks.
All 1,621 constants, 2,059 formula texts and 604 spill children matched.
There were no refusals. Reopening the seven workbooks and two controls
in a new Excel session reproduced all 66 states exactly.

| Source group | Workbooks | States | Formula observations | Matched | Different |
|---|---:|---:|---:|---:|---:|
| Engine reports and conformance examples | 28 | 261 | 1,303 | 1,293 | 10 |
| Creator posts | 13 | 99 | 549 | 472 | 77 |
| Gists | 7 | 53 | 207 | 207 | 0 |

### A name changes what SUBTOTAL counts

[Dave Bruns on SUBTOTAL](https://exceljet.net/functions/subtotal-function)
explains how Excel avoids counting a subtotal twice. The question here is
whether the outer formula treats a name the same way as a direct call.

Put 2 and 3 in A1 and A2. In both workbooks B1 is `=SUBTOTAL(9,A1:A3)`
and B2 is `=SUM(A1:A3)`. A3 evaluates to 5 in each. Only the way A3
computes it changes.

| A3 | Excel B1 | DNA Calc B1 | B2 in both |
|---|---:|---:|---:|
| [Direct call](creator-subtotal-direct/scenario.json) `=SUBTOTAL(9,A1:A2)` | 5 | 5 | 10 |
| [Name](creator-subtotal-name/scenario.json) `=InnerTotal`, defined as `=SUBTOTAL(9,Grid!$A$1:$A$2)` | 10 | 5 | 10 |

The [named case](creator-subtotal-name/excel.json) starts with binary64
`4024000000000000` in Excel and `4014000000000000` in DNA Calc. After
changing A1 to 7 and rebuilding, B1 is 20 versus 10. The direct control
matches through both rebuilds. The same distinction appears with a
[named LAMBDA](creator-subtotal-lambda/scenario.json), an
[alias](creator-subtotal-alias/scenario.json) and
[AGGREGATE options 0 and 2](creator-aggregate-name/scenario.json).
Option 4 includes the inner value on both sides.

### COUNTIFS and the order of criteria

[EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118)
suggested putting a count inside its own range. With iteration off, A2 is
`=COUNTIFS(A1:D1,"y",A2:D2,"<>")`. A1 stays `n` so the first criterion
excludes the formula's column. B3 counts only columns B through D.

In the [case with the excluding criterion first](other-ep-count-self-first/excel.json), A2 starts
at 2 on both sides. Change D1 from `n` to `y`. Excel returns 3 and DNA Calc
retains 2. B3 returns 3 in both. At the final rebuild Excel returns 1 in A2
and DNA Calc still holds 2. The dependent A3 also differs at five states.

[Reversing the criteria](other-ep-count-self-last/excel.json) changes Excel's
own behaviour. A2 starts at 1 and stays there across the edits in both engines,
even while B3 changes. The agreement here depends on which pair comes first.

Replay both comparisons from the repository root.

```powershell
cargo xtask scenario --case creator-subtotal-name --case creator-subtotal-direct --case other-ep-count-self-first --case other-ep-count-self-last --out target/names-and-counts
```

## Other spreadsheet implementations

The [47 source links](#other-implementation-sources) cover EPPlus, HyperFormula,
IronCalc, ClosedXML, Excelize, Apache POI, Formula.js, Pycel, Python's
`formulas` package and Univer. We wrote our own small workbooks based on the
reported behaviours. The results compare DNA Calc with Excel for Windows.
They do not measure these third-party implementations.

### A conditional sum that includes its own address

Start with [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687)
and [the Excel readings](other-ep-excluded-sumif/excel.json). Iteration is off.

| Row | A | B | C | D |
|---|---|---|---|---|
| 1 | in | 2 | `=B3+10` | `=SUMIF(A1:A2,"in",B1:B2)` |
| 2 | in | 4 | | |
| 3 | out | `=SUMIF(A1:A3,"in",B1:B3)` | | |

Both totals start at 6. Replace B1 with 5. A3 stays `out` for the entire
test, so B3 is never a selected input. Excel returns 9 in B3 and 19 in C1.
DNA Calc returns 6 and 16. D1 returns 9 in both. B3 remains different after
ordinary calculation, full calculation and dependency rebuild. At state 1
the B3 binary64 values are `4022000000000000` and `4018000000000000`.

| Excel readings | Failed formula observations | What changes |
|---|---:|---|
| [SUMIF](other-ep-excluded-sumif/excel.json), [SUMIFS](other-ep-excluded-sumifs/excel.json), [AVERAGEIF](other-ep-excluded-average/excel.json) | 48 | The formula row stays excluded. The first edit changes the average from 3 to 4.5 in Excel. DNA Calc keeps 3. |
| [Enter after opening](other-ep-excluded-entry/excel.json) | 8 | B3 starts blank. When the formula is entered Excel returns 6 and DNA Calc returns 0. Shortening both ranges by one row restores agreement. |
| [Toggle SUMIF](other-ep-conditional-sumif/excel.json), [toggle SUMIFS](other-ep-conditional-sumifs/excel.json) | 32 | The mismatch starts before the row is selected. After excluding it again Excel returns 13 and DNA Calc retains 6. |
| [Two criteria in SUMIFS](other-ep-multi-sum/excel.json) and [AVERAGEIFS](other-ep-multi-average/excel.json) | 24 | One of the two tests always excludes the formula row. Reversing their order gives the same discrepancy. Both engines agree on the two-row control. |

The [short range](other-ep-excluded-short/scenario.json), [IF guard](other-ep-conditional-guard/scenario.json)
and [COUNTIFS](other-ep-multi-count/scenario.json) controls agree. These
observations narrow the problem to how conditional aggregates handle potential
self-references. They do not establish which internal calculation step is responsible.

### Results for the additional 64 workbooks

On 2026-12-27, Excel for Windows 16.0.20729.20116 (en-ZA) recorded 468 states.
The DNA Calc scenario runner built from `13ca3626a` matched **1,662 of 1,774**
formula observations, including 23 held values. The 112 mismatches above
include repeated readings and dependent cells across eight workbooks. There
were no refusals or missing states. All 2,009 constant observations, 1,774
formula texts and 70 spill children matched. All 12 workbooks reopened in a
fresh Excel session, including the eight with discrepancies, reproduced
their recorded states exactly.

The [RAND case](other-pf-random-reuse/scenario.json) compares Boolean
relationships between draws. Independent draws could coincide by chance.
The [formula replacement case](other-uf-replace-reader/scenario.json) checks
sequential edits in manual mode. It does not simulate concurrent callbacks.

To reproduce the difference alongside the short-range control, run

```powershell
cargo xtask scenario --case other-ep-excluded-sumif --case other-ep-excluded-short --case other-ep-excluded-entry --out target/conditional-sum
```

## Williams and Microsoft

DNA Calc matches Excel on all 2,414 formula observations of the 64 Williams and Microsoft cases, and on
all 2,133 of the 15 workbooks that followed from them. The first run, on
27 December 2026, matched 2,387 (98.88%). It exposed two differences, both
repaired the same day:

- **Row-major recalculation (7 mismatches).** In manual mode, Excel uses
  the old value of a cell that comes later in the range. DNA Calc calculated that
  precedent first. See [the forward chain](cw-order-forward/scenario.json)
  at step 4 and [the two-row block](ms-order-block/scenario.json) at step 3.
- **Long text in CHOOSE (20 mismatches).** With an array selector, Excel
  returns `#VALUE!` at 256 and 257 characters, while DNA Calc returned the text.
  Both agree at 255. [The boundary test](cw-lifting-width/scenario.json),
  [legacy and dynamic arrays](cw-lifting-legacy/scenario.json) and
  [the scalar and IF controls](ms-choose-text/scenario.json) isolate the difference.

See [what the first run found](#what-the-first-run-found), [the questions that
followed](#questions-that-followed) and the
[full index of tests and sources](#index-of-statements). To replay just
the five workbooks that differed, run this from the repository root.

```powershell
cargo xtask scenario --case cw-order-forward --case ms-order-block --case cw-lifting-width --case cw-lifting-legacy --case ms-choose-text --out target/statement-differences
```

### Sources

These 64 cases join the [engine corpus](README.md). They cover 33 sources. Each
`scenario.json` pairs a paraphrased statement and a link with a workbook, the
reason for the chosen inputs, and a sequence of operations. The expected values
come from Excel for Windows. A historical statement is a reason to try a case.
Excel's recorded behavior on the identified build determines the comparison.

Start with Charles Williams's [Decision Models](https://www.decisionmodels.com/)
and [Excel and UDF Performance Stuff](https://fastexcel.wordpress.com/). For the
historical comparison see Microsoft's [Excel 2003 Calculate reference](https://learn.microsoft.com/en-us/previous-versions/office/developer/office-2003/aa223802%28v%3Doffice.11%29)
and [notes on changes made in Excel 2003](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq).
The [Excel team's dynamic arrays post](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944)
extends the same questions to references that change shape.

## Run from the repository root

```powershell
# Replay all 1958 cases against saved Excel readings.
pwsh -File tools/excel-session/statement-cases.ps1

# Replay the 171 cases from other implementations and conformance reports.
pwsh -File tools/excel-session/statement-cases.ps1 -Group other

# Replay all 553 cases from reports, mailing lists, Gists and creator posts.
pwsh -File tools/excel-session/statement-cases.ps1 -Group deep

# For one source group, choose gc, lo, gist, creator, other, cw or ms.
pwsh -File tools/excel-session/statement-cases.ps1 -Group gist

# Reopen the same workbooks in a private Excel for Windows session, take new
# readings and replay them. The checked-in readings stay intact.
pwsh -File tools/excel-session/statement-cases.ps1 -FreshExcel

# The native runner can replay a single case without PowerShell or Excel.
cargo xtask scenario --case cw-order-forward --out target/order
```

The script prints a new directory under `target/statements`. Look in
`comparison/summary.json` for totals and `comparison/<case>.json` for each difference,
including the state, operation, address, Excel and DNA values, and provenance.
With `-FreshExcel`, the matching source, workbook and new observations are in
`cases/<case>/`. Inspect `raw/scenario-job.json` for capture errors.
If a local EXCatalog add-in blocks COM with its custom UI runtime error,
add `-DismissCatalogError` to the fresh run. This closes only that startup
notice in the newly launched test process and records the action in
`session/events.jsonl`. No add-in or security settings change.

The default command reports differences and fails on an incomplete run. Add
`-Strict` to fail on any reported difference, including formula text, sheet
order, constants and spill cells. This currently exits nonzero. For the
existing regression check use `cargo test -p workbook-cases`. It checks the
registered per-case counts and hashes and the completeness of these readings.
It permits improvements. A new difference can offset a repaired one in the
same case, so use the full difference reports to check a repair.

## Deep behaviour tests

The 86 workbooks draw on 19 GridCraft reports, 23 LibreOffice Calc reports,
seven Gists and ten articles. They are small examples written for this suite.
An open or closed report suggests an experiment. Only Excel for Windows supplies
the expected results. We did not run the other engines or use third-party workbooks.
These cases test visible behaviour and do not reproduce every condition of the
reports, such as a particular Calc threading configuration or the order of
calls inside Excel. For Gists about evaluation, the recorded answers establish
which errors and values reach cells.

### What to compare

- [A split cycle](lo-loop-split/scenario.json), [a single path](lo-loop-single/scenario.json)
  and [a range sum](lo-loop-range/scenario.json) solve the same equation.
  Check E2 against the positive root in F2 and the residual in G2 after
  changing the input and changing it back. The workbook's iteration tolerance
  controls when calculation stops. Comparison still uses every bit.
- [Early](gc-vanish-early/scenario.json), [late](gc-vanish-late/scenario.json)
  and [manual](gc-vanish-manual/scenario.json) readers use INDIRECT to read a
  spill child. Watch the reader after that child disappears. The
  [long chain](gc-chain-long/scenario.json) also tests whether a change
  reaches a reader twelve spills away.
- [Omitted arguments](gist-omitted-slot/scenario.json) distinguish a missing
  position, a reference to a blank and an empty string. [Forwarding](gist-omitted-forward/scenario.json)
  passes the argument through another function or a LET binding.
- [SUMIFS over a spill](creator-sumifs-spill/scenario.json) and
  [over an array in memory](creator-sumifs-memory/scenario.json) compare
  ranges with arrays holding the same records. Excel rejected CHOOSECOLS
  directly in the range slots during entry. The runnable probe uses LET to
  pass the columns and checks reference identity separately.

### New results

On 2026-12-27 we recorded Excel for Windows 16.0.20729.20116, Current Channel,
en-ZA. We reopened 20 of the workbooks in fresh Excel processes, including
all eight with value or formula-text differences. Their recorded states
repeated exactly. DNA Calc at `13ca3626a` opened the same saved workbooks.
Each row counts a formula once per
observed state, including the open at state 0. A spill with an incorrect child
counts as a mismatch at its anchor even if the top-left values agree.

| Source | Books | States | Formula observations | Matched | Failed | Differing spill cells | Differing formula texts |
|---|---:|---:|---:|---:|---:|---:|---:|
| [GridCraft](#gridcraft-reports) | 24 | 222 | 1,071 | 1,061 | 10 | 85 | 0 |
| [LibreOffice](#libreoffice-calc-reports) | 26 | 182 | 1,290 | 1,290 | 0 | 0 | 0 |
| [Gists](#github-gists) | 19 | 127 | 518 | 493 | 25 | 10 | 0 |
| [Creator posts](#creator-posts) | 17 | 109 | 453 | 453 | 0 | 0 | 14 |
| Total | 86 | 640 | 3,332 | 3,297 | 35 | 95 | 14 |

All 1,908 constant observations matched. There were 53 held matches, no
refusals and no missing states. Spill counts overlap the formula counts.
Repeated failures in one workbook can have the same cause.

| Excel readings | States | What to inspect |
|---|---|---|
| [SCAN with addition](gist-scan-plus/excel.json) and [subtraction](gist-scan-minus/excel.json) | 0, 2, 3, 6 | B3, D1 and E1. Between 10¹⁵ and −10¹⁵, insert 0.125, 0.25, 0.5 or 0.1. Excel returns zero. DNA Calc retains 0.125, 0.25, 0.5 or 0.125 respectively. The engines agree with 1 and 2. They also agree on the worksheet recurrence in C1:C3 and the [SUM control](gist-scan-sum/excel.json). |
| [Two-dimensional SCAN](gist-scan-direction/excel.json) | 0 | Excel returns 0 and 0.2 at D2:E2. DNA Calc returns 0.125 and 0.325. The transposed control agrees. |
| [Spill into its own source](gc-self-overlap/excel.json) | 1–6 | B3 references A1:C5. Excel shows numeric zero without spill children. DNA Calc shows the text `start` and 14 children. The difference persists through rebuild and disappears when the source shrinks to A1:C2. |
| [Competing spills](gc-unblock-shrink/excel.json) | 3 | After D1 returns from 2 to 4, Excel shows `#SPILL!` in B1 and F3 and removes B2. DNA Calc retains the two-cell spill with 1 and 2 and its sum of 3. |
| [Fill across a spill](gc-fill-crossing/excel.json) | 4, 5 | After clearing B4, Excel's G2 reader of E3 still shows `#SPILL!` and DNA Calc shows zero. A normal calculation leaves the difference visible. |
| [EDATE](creator-lift-edate/excel.json) and [EOMONTH](creator-lift-eomonth/excel.json) | 0–6 | Formula text only. DNA Calc renders the first argument of C1 as `@A1:A3` and Excel shows `A1:A3`. The values agree, including the unary-plus controls. |

For a small reproduction of the numeric result, run

```powershell
cargo xtask scenario --case gist-scan-plus --case gist-scan-minus --case gist-scan-sum --out target/scan
```

In `target/scan/gist-scan-plus.json`, compare the state 0 readings for D1
(REDUCE). The Excel bits are `0000000000000000` and the DNA Calc bits are
`3fc0000000000000`. B1 is also flagged because of its child B3.

## What the first run found

The two runs on 2026-12-27 used Excel for Windows 16.0.20729.20116, Current
Channel, en-ZA, and DNA Calc at `21b0eb35b` with the scenario changes here.
Excel accepted every step. The second run reopened all 64 books in a fresh
Excel process. All 64 comparison reports and the summary matched byte for
byte. Counts below are for one run. State 0 is the open. The first operation
in `steps` produces state 1.

| Cases | Workbooks | States | Formula cells across states | Matched | Failed | Held matches |
|---|---:|---:|---:|---:|---:|---:|
| Williams | 26 | 234 | 897 | 884 | 13 | 143 |
| Microsoft | 38 | 303 | 1,517 | 1,503 | 14 | 134 |
| Total | 64 | 537 | 2,414 | 2,387 (98.88%) | 27 | 277 |

Seven comparisons differed after row-major calculation. The other 20
involved long text in array CHOOSE. There were no refusals or missing readings.
The 1,534 constant comparisons, 2,414 formula texts and 272 spill children all
matched. Counts include repeated observations of the same defect and its
downstream consequences. The suite was selected for edge cases, so its match
rate does not estimate the rate in ordinary workbooks.

| Case and Excel evidence | States | Cells | First difference |
|---|---|---|---|
| [cw-order-forward](cw-order-forward/excel.json) | 4, 5, 9 | B1, C1 at 4 and 9, B1 at 5 | In manual mode, after changing A1 from 2 to 7, one row-major pass produces 13, 12, 21 in B1:D1. DNA Calc already had 43, 42, 21. Subsequent passes converge. |
| [ms-order-block](ms-order-block/excel.json) | 3 | B1, C2 | In a two-row rectangle Excel reads the old B2 in B1 and the new B2 in C2. Excel returns 21 and 111. DNA Calc returned 91 and 181. |
| [cw-lifting-width](cw-lifting-width/excel.json) | 1, 2 | D1 | At 256 and 257 characters Excel returns #VALUE! for LEN over array CHOOSE. DNA Calc returned the length. |
| [cw-lifting-legacy](cw-lifting-legacy/excel.json) | 1–3 | C1, E1 | Dynamic and legacy array CHOOSE both show the error in Excel. DNA Calc returned text. Both IF controls return text. |
| [ms-choose-text](ms-choose-text/excel.json) | 2–4 | D1, E1, G1, H1 | Both referenced text and inline REPT show the split. The scalar CHOOSE control and 255-character case agree. A full calculation retains the difference. |

The [Microsoft method description](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder)
and [Williams's range notes](https://www.decisionmodels.com/calcsecretsg.htm) distinguish row order from
dependency order. The Excel job calls the specified method. In DNA Calc,
[`HostSession::calculate_row_major`](../../../../../crates/calc-host/src/row_major.rs)
calculates a range that way, for the object model and for the scenario runner.

## Questions that followed

The two differences left open where each rule ends. Fifteen more workbooks asked
Excel (the same build, en-ZA), in three rounds. The last round put fresh
questions after the rules were written down.

| Cases | What Excel answered |
|---|---|
| [row-major-then-f9](row-major-then-f9/scenario.json), [row-major-outside](row-major-outside/scenario.json), [row-major-dynamic](row-major-dynamic/scenario.json), [row-major-text-tables](row-major-text-tables/scenario.json) | Each formula runs once, in reading order, on the values the cells hold, also with spills and INDIRECT. The cells still wait for F9 afterwards. |
| [row-major-circle](row-major-circle/scenario.json), [row-major-circle-off](row-major-circle-off/scenario.json), [row-major-circle-passes](row-major-circle-passes/scenario.json), [row-major-circle-fresh](row-major-circle-fresh/scenario.json) | The same holds for circular formulas, with iteration on or off and whatever the maximum number of iterations. `=D1+1` in D1 goes up by 1 for each call. Range.Calculate leaves the circle as it is. |
| [circle-automatic](circle-automatic/scenario.json) | Under automatic calculation both range methods do what F9 does: every circle of the workbook goes on, wherever the range lies. DNA Calc reported a failure here. |
| [lifted-text-choose](lifted-text-choose/scenario.json), [lifted-text-others](lifted-text-others/scenario.json), [lifted-text-arrays](lifted-text-arrays/scenario.json), [lifted-text-errors](lifted-text-errors/scenario.json), [lifted-text-readers](lifted-text-readers/scenario.json), [lifted-text-fresh](lifted-text-fresh/scenario.json) | IFERROR and IFNA have the limit of 255 too when their first argument is an array: longer text counts as `#VALUE!`. ERROR.TYPE has it always. IF, IFS, SWITCH and the other functions asked have none. HYPERLINK gives every link of an array the first of its names. |

Twenty-five more followed on the same day, on what the repairs left open:

| Cases | What they ask |
|---|---|
| [spill-own-source](spill-own-source/scenario.json), [spill-own-source-stored](spill-own-source-stored/scenario.json), [spill-own-source-readers](spill-own-source-readers/scenario.json), [spill-turns](spill-turns/scenario.json), [circle-spill-readers](circle-spill-readers/scenario.json), [circle-readers](circle-readers/scenario.json) | Spills over their own source, as entered, as opened from a file, and once unblocked, with the cells that read them. |
| [array-own-cells](array-own-cells/scenario.json), [array-own-cells-iterated](array-own-cells-iterated/scenario.json) | Twelve old array formulas that read their own cells: which stand on a circle, and what they show. |
| [own-cell-left-out](own-cell-left-out/scenario.json), [own-cell-iterated](own-cell-iterated/scenario.json) | Functions with a condition that leaves the formula's own row out. |
| [circle-part](circle-part/scenario.json), [circle-part-five](circle-part-five/scenario.json), [circle-part-off](circle-part-off/scenario.json), [table-range-calculate](table-range-calculate/scenario.json) | Range.Calculate on part of a circle, and on a what-if table. |
| [show-rows-filter](show-rows-filter/scenario.json), [subtotal-nested](subtotal-nested/scenario.json), [near-zero-lambda](near-zero-lambda/scenario.json), [toolpak-shown](toolpak-shown/scenario.json), [signed-zeros](signed-zeros/scenario.json) | Rows shown under a filter, nested totals, sums near zero, and formula texts. |
| [table-input-deleted](table-input-deleted/scenario.json), [table-input-deleted-manual](table-input-deleted-manual/scenario.json), [reference-deleted-manual](reference-deleted-manual/scenario.json), [list-rows-all-deleted](list-rows-all-deleted/scenario.json), [list-rows-all-deleted-manual](list-rows-all-deleted-manual/scenario.json), [transposed-whole-lines](transposed-whole-lines/scenario.json) | What stays when the cells a formula names are deleted, and whole rows and columns pasted transposed. |

Six more followed on what-if tables, after the cases gc-trialspill-*:

| Cases | What Excel answered |
|---|---|
| [trialarray-legacy-anchor](trialarray-legacy-anchor/scenario.json), [trialarray-legacy-child](trialarray-legacy-child/scenario.json), [trialarray-legacy-single](trialarray-legacy-single/scenario.json) | An input cell of a Ctrl+Shift+Enter array gives `#REF!` too, the only cell of one included. |
| [trialarray-blocked](trialarray-blocked/scenario.json) | A blocked anchor as input gives `#REF!`; the blocking cell as input gives values until the way is free. |
| [trialarray-two-inputs](trialarray-two-inputs/scenario.json), [trialarray-manual](trialarray-manual/scenario.json) | One of two input cells in a spill is enough. Under manual calculation the change shows at the next calculation. |

Eight more asked when such a table calculates again, after the cases other-trialform-*. One rule fits all answers:
a change stops at cells that are calculated every time anyway, and a table is no such cell when its input cell alone
is volatile.

| Cases | What Excel answered |
|---|---|
| [trialstale-from](trialstale-from/scenario.json), [trialstale-to](trialstale-to/scenario.json) | A volatile formula in the input cell (OFFSET, RAND, NOW, an IF with RAND in the branch not taken), or in a cell it reads, keeps its replacement from the table. An ordinary one does not. |
| [trialstale-refresh](trialstale-refresh/scenario.json), [trialdue-rows](trialdue-rows/scenario.json) | Entering a formula or a row or column value of the table calculates the whole table. The input cell, its precedents, Range.Calculate, Worksheet.Calculate and F9 do not. |
| [trialstale-header](trialstale-header/scenario.json), [trialdue-changes](trialdue-changes/scenario.json) | A volatile cell that reaches the table past its input cell makes it calculate every time. |
| [trialdue-unread](trialdue-unread/scenario.json) | A table whose formulas do not read the input cell does not notice its change, not even to an array. |
| [trialstale-manual](trialstale-manual/scenario.json) | Under manual calculation the same holds at the next calculation. |

`trialstale-draws` of the same set is not here, because its RAND cells never compare.

What no workbook here can show: how often a function is called, which needs a
function that counts, and what conditional formats do during a range calculation.

## Reading the evidence

- Numeric results are encoded as 16 hex digits of binary64 from Excel Value2.
  DNA Calc compares the bits directly. No decimal rounding or tolerance is
  applied. Error codes, logical values, text and spill boundaries matter too.
  In `ms-fp-residue` the three inputs differ by one unit in the last place
  (the spacing between adjacent representable numbers) around 0.3.
- The original set includes 43 observations on the `Draw` sheets of `cw-name-draw` and
  `cw-volatile-chain` that compare type and whether the value changed. The engines
  have independent random streams. The other 2,371 formula observations use
  the regular exact comparison. Randomness also appears inside formulas that
  return exact Boolean relations, such as whether a branch reused a draw.
  Independent draws could coincide by chance.
- Held matches are values calculated earlier by DNA Calc and retained under
  manual mode. A saved Excel cache cannot earn a match. The replay checks
  workbook states after operations. It cannot prove a particular count of
  function invocations, scheduling order or dirty flags when the visible
  states are identical. For example, `cw-sumif-tail` tests whether an edit
  outside the written sum range changes the result.
- These cases are authored directly. To change one, edit its source and steps
  together, build the changed workbook in a new scratch folder with only its
  scenario, and follow [Taking the Excel readings](README.md#taking-the-excel-readings).
  A fresh comparison reuses the saved book, so use a new build for changed
  workbook definitions. Keep observed failures visible when reviewing the
  [recorded summary](summary.json).

## Index of statements

### Charles Williams

| Case | Statement to probe | Source section |
|---|---|---|
| [cw-branch-cycle](cw-branch-cycle/scenario.json) | IF and CHOOSE can skip unused expressions while IFS and SWITCH can evaluate them. | [Scalar IF, CHOOSE, IFS and SWITCH](https://fastexcel.wordpress.com/2023/01/03/short-circuiting-excel-formulas-if-choose-ifs-and-switch/) |
| [cw-branch-errors](cw-branch-errors/scenario.json) | An unused scalar IF or CHOOSE alternative can be skipped. | [Scalar short-circuiting](https://fastexcel.wordpress.com/2023/01/03/short-circuiting-excel-formulas-if-choose-ifs-and-switch/) |
| [cw-branch-logic](cw-branch-logic/scenario.json) | AND and OR can still evaluate later arguments after the logical result appears settled. | [IF(), CHOOSE(), AND(), OR()](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-chain-rewire](cw-chain-rewire/scenario.json) | A formula may need a precedent that lies later in the current calculation sequence. | [Forward References](https://www.decisionmodels.com/calcsecretsc.htm) |
| [cw-cycle-multiple](cw-cycle-multiple/scenario.json) | The largest change in an iteration can govern convergence. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-order](cw-cycle-order/scenario.json) | Williams describes row-wise updates of unresolved cells during iteration. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-step](cw-cycle-step/scenario.json) | A switch can open a loop, and a one-iteration limit lets F9 advance it step by step. | [Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-threshold](cw-cycle-threshold/scenario.json) | Iteration ends at a maximum pass count or when the largest update is less than the change threshold. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-index-areas](cw-index-areas/scenario.json) | The fourth INDEX argument can select one of several areas on a sheet. | [The Reference form of INDEX](https://fastexcel.wordpress.com/2016/04/25/indirect-excels-most-evil-function/) |
| [cw-index-endpoint](cw-index-endpoint/scenario.json) | INDEX can supply the second endpoint of a range and affect recalculation at open. | [Volatile only at Workbook Open](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-indirect-structure](cw-indirect-structure/scenario.json) | A text address in INDIRECT does not follow structural changes like a direct reference. | [Structural changes](https://fastexcel.wordpress.com/2016/04/25/indirect-excels-most-evil-function/) |
| [cw-lifting-legacy](cw-lifting-legacy/scenario.json) | Array selection can reuse a scalar branch value. Williams reports that the older IF text length limit was fixed. | [Lifting and the former text length limit](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lifting-once](cw-lifting-once/scenario.json) | An array IF evaluates a scalar branch once and reuses the result for the relevant elements. | [Lifting](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lifting-width](cw-lifting-width/scenario.json) | The former limit of 255 characters on array IF results has been removed. | [255 character limit in Lifting](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lookup-gap](cw-lookup-gap/scenario.json) | Approximate VLOOKUP can return a smaller key when an exact key is missing. | [The magic solution](https://fastexcel.wordpress.com/2012/03/29/vlookup-tricks-why-2-vlookups-are-better-than-1-vlookup/) |
| [cw-match-mixed](cw-match-mixed/scenario.json) | MATCH can distinguish numeric keys from numeric text in approximate searches. | [Mixed Numbers and Textual Numbers](https://fastexcel.wordpress.com/2011/09/18/does-match-handle-mixed-alphabetic-and-numeric-data-when-sorted/) |
| [cw-name-draw](cw-name-draw/scenario.json) | Different uses of a defined formula can cause separate evaluations. | [When names are evaluated](https://www.decisionmodels.com/calcsecretsb.htm) |
| [cw-name-retarget](cw-name-retarget/scenario.json) | A change to a name can make formulas using it need recalculation. | [Formula evaluation circumstances](https://www.decisionmodels.com/calcsecretsb.htm) |
| [cw-order-forward](cw-order-forward/scenario.json) | Excel 2007 introduced a separate row-major call for the older traversal order, distinct from dependency-aware Calculate. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-range-forward](cw-range-forward/scenario.json) | Range.Calculate resolves dependencies inside the selection and leaves outside dependents alone. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-range-stale](cw-range-stale/scenario.json) | A range calculation is local to the selected cells. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-sheet-clean](cw-sheet-clean/scenario.json) | Since version 2308 a worksheet calculation clears the dirty flags of cells it calculates. | [Sheet Calculate Change, version 2308](https://fastexcel.wordpress.com/2024/02/24/sheet-calculate-change/) |
| [cw-sheet-roundtrip](cw-sheet-roundtrip/scenario.json) | Sheet calculation can read uncalculated values on other sheets and leave its own external dependents stale. | [Calculate Worksheet, Manual Mode](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-sumif-rectangle](cw-sumif-rectangle/scenario.json) | SUMIF aligns the summed area to the criteria dimensions starting at the first sum cell. | [Excel’s Volatile Functions, SUMIF](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-sumif-tail](cw-sumif-tail/scenario.json) | With a short sum_range, SUMIF still reads a rectangle as large as the criteria range. Williams reports different volatility for the two spellings. | [Excel’s Volatile Functions, SUMIF](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-volatile-chain](cw-volatile-chain/scenario.json) | Direct dependents of a volatile formula recalculate on each recalculation. | [Dependents of Volatile functions](https://www.decisionmodels.com/calcsecretsi.htm) |

### Microsoft

| Case | Statement to probe | Source section |
|---|---|---|
| [ms-3d-membership](ms-3d-membership/scenario.json) | Sheets added within a 3-D span contribute to its aggregation. Moving them outside removes them. | [Insert or copy, move and delete sheets](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) |
| [ms-3d-reverse](ms-3d-reverse/scenario.json) | Passing the opposite end of a 3-D interval can replace one endpoint with an interior sheet. | [Move an endpoint](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) |
| [ms-aggregate-options](ms-aggregate-options/scenario.json) | Both options skip errors, but only option 2 also skips nested subtotals and aggregates. | [Options 2 and 6](https://support.microsoft.com/en-us/excel/functions/aggregate-function) |
| [ms-blank-types](ms-blank-types/scenario.json) | COUNTBLANK counts a formula returning empty text but excludes numeric zero. | [Remarks](https://support.microsoft.com/en-us/excel/functions/countblank-function) |
| [ms-choose-text](ms-choose-text/scenario.json) | An array index changes how CHOOSE evaluates its alternatives. | [Remarks, array selector](https://support.microsoft.com/en-us/excel/functions/choose-function) |
| [ms-cycle-break](ms-cycle-break/scenario.json) | A dependency that leads back to the formula is circular, including through another cell. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-cycle-cross-sheet](ms-cycle-cross-sheet/scenario.json) | An iterative calculation can use the previous result to begin the next pass. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-datatable-column](ms-datatable-column/scenario.json) | A one-variable data table substitutes each listed input into the calculation. | [Calculation Modes, Commands, Selective Recalculation, and Data Tables](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-datatable-grid](ms-datatable-grid/scenario.json) | A two-variable data table varies both inputs while producing one result grid. | [Calculation Modes, Commands, Selective Recalculation, and Data Tables](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-date-1900](ms-date-1900/scenario.json) | Excel retains a fictitious leap day in 1900 and its weekday calculations before March differ from the Gregorian calendar. | [More Information](https://learn.microsoft.com/en-us/office/troubleshoot/excel/wrongly-assumes-1900-is-leap-year) |
| [ms-dirty-branch](ms-dirty-branch/scenario.json) | The dependency chain must accommodate newly required precedents. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-dirty-manual](ms-dirty-manual/scenario.json) | Excel tracks changes to dependencies even in manual mode. | [Calculation process](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) |
| [ms-dirty-same](ms-dirty-same/scenario.json) | Dependents can recalculate even when the intermediate value stays the same. | [Smart recalculation](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) |
| [ms-dirty-type](ms-dirty-type/scenario.json) | Changes to data mark both direct and transitive dependents for recalculation. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-filter-empty](ms-filter-empty/scenario.json) | A filter with no matching rows needs a fallback to avoid an empty-array error. An error in its mask propagates. | [Notes](https://support.microsoft.com/en-us/excel/functions/filter-function) |
| [ms-fp-entry](ms-fp-entry/scenario.json) | Excel limits significant digits for decimal input. | [Precision](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-overflow](ms-fp-overflow/scenario.json) | An out-of-range positive result can produce a numeric error. | [Maximum/Minimum Limitations](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-residue](ms-fp-residue/scenario.json) | Excel can compensate for near cancellation in addition and subtraction. | [Example when a value reaches zero](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-ties](ms-fp-ties/scenario.json) | A small addend can disappear when added to a much larger value. | [Precision](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-underflow](ms-fp-underflow/scenario.json) | Excel does not store subnormal values and reports a result below its range as zero. | [Maximum/Minimum Limitations](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-intersection-reference](ms-intersection-reference/scenario.json) | The @ operator selects an aligned cell from a range but the upper left element from a value array. | [What is implicit intersection?](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) |
| [ms-let-once](ms-let-once/scenario.json) | A LET binding can reuse the same computed value multiple times. | [Performance](https://techcommunity.microsoft.com/blog/excelblog/announcing-let/1233572) |
| [ms-linest-rank](ms-linest-rank/scenario.json) | LINEST may remove redundant predictors and adjust the degrees of freedom. | [Remarks on collinearity](https://support.microsoft.com/en-us/excel/functions/linest-function) |
| [ms-offset-name](ms-offset-name/scenario.json) | OFFSET can return a reference whose height comes from another expression. | [Description and height](https://support.microsoft.com/en-us/excel/functions/offset-function) |
| [ms-offset-window](ms-offset-window/scenario.json) | OFFSET produces a movable reference and rejects coordinates outside the grid. | [Remarks](https://support.microsoft.com/en-us/excel/functions/offset-function) |
| [ms-operator-power](ms-operator-power/scenario.json) | Negation and percent bind before exponentiation, and operators at the same level associate left to right. | [Operator precedence](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) |
| [ms-operator-reference](ms-operator-reference/scenario.json) | Excel evaluates reference operators before arithmetic. | [Reference operators](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) |
| [ms-order-block](ms-order-block/scenario.json) | CalculateRowMajorOrder traverses a rectangle in reading order, as older versions of Excel did for range calculation. | [Remarks](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) |
| [ms-product-coercion](ms-product-coercion/scenario.json) | SUMPRODUCT treats non-numeric array entries as zero and expects equal dimensions. | [Remarks](https://support.microsoft.com/en-us/excel/functions/sumproduct-function) |
| [ms-rsq-2003](ms-rsq-2003/scenario.json) | Excel 2003 changed the statistical algorithm to reduce numerical instability under large translations. | [Results in Excel 2003 and later versions](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq) |
| [ms-scope-2003](ms-scope-2003/scenario.json) | Calculate can target the application, a worksheet or a range. | [Excel 2003 VBA Language Reference, Calculate Method](https://learn.microsoft.com/en-us/previous-versions/office/developer/office-2003/aa223802%28v%3Doffice.11%29) |
| [ms-spill-groups](ms-spill-groups/scenario.json) | A SUMIF using spilled criteria can grow when a new unique key appears. | [Referencing the spill range using A1# notation](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-spill-obstacle](ms-spill-obstacle/scenario.json) | A blocked spill shows an error and can expand after the obstruction is removed. | [Spilling](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-spill-resize](ms-spill-resize/scenario.json) | A spill reference follows changes in the size of its source array. | [Referencing the spill range using A1# notation](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-subtotal-nested](ms-subtotal-nested/scenario.json) | SUBTOTAL excludes nested subtotals from a reference. | [Remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) |
| [ms-sum-delete](ms-sum-delete/scenario.json) | Deleting a cell inside a SUM range can shrink the reference whereas explicit addition can retain a broken reference. | [Problems after deleting rows or columns](https://support.microsoft.com/en-us/excel/functions/sum-function) |
| [ms-table-resize](ms-table-resize/scenario.json) | Structured references follow changes in the data area of a table. | [Structured reference syntax](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) |
| [ms-variance-2003](ms-variance-2003/scenario.json) | Excel 2003 also revised variance and standard deviation calculations to reduce cancellation. | [Conclusions, VAR and STDEV](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq) |

## Deep behaviour index

Each scenario includes the workbook definition, the sequence of operations
and the purpose of its controls. Open the adjacent `excel.json` for readings.

### GridCraft reports

| Source | Scenario | What prompted the test |
|---|---|---|
| [GridCraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-chain-long](gc-chain-long/scenario.json) | A chain that reads only spill children can settle too early if propagation stops after a fixed number of passes. |
| [GridCraft #2320](https://github.com/storytold/gridcraft/issues/2320) | [gc-chain-short](gc-chain-short/scenario.json) | A chain that reads only spill children can settle too early if propagation stops after a fixed number of passes. |
| [GridCraft #964](https://github.com/storytold/gridcraft/issues/964) | [gc-contest-horizontal](gc-contest-horizontal/scenario.json) | The first of two intersecting spills may lose ownership of their shared cells on a full calculation. |
| [GridCraft #1190](https://github.com/storytold/gridcraft/issues/1190) | [gc-contest-vertical](gc-contest-vertical/scenario.json) | The first of two intersecting spills may lose ownership of their shared cells on a full calculation. |
| [GridCraft #5232](https://github.com/storytold/gridcraft/issues/5232) | [gc-contest-volatile](gc-contest-volatile/scenario.json) | Readers of the blocked anchor of overlapping volatile arrays can see its proposed value instead of an error. |
| [GridCraft #4470](https://github.com/storytold/gridcraft/issues/4470) | [gc-cycle-direct](gc-cycle-direct/scenario.json) | A spill can depend on a future child through direct lookup. Recalculation may change the resulting values. |
| [GridCraft #5234](https://github.com/storytold/gridcraft/issues/5234) | [gc-cycle-indirect](gc-cycle-indirect/scenario.json) | A spill can depend on a future child through indirect lookup. Recalculation may change the resulting values. |
| [GridCraft #5234](https://github.com/storytold/gridcraft/issues/5234) | [gc-cycle-let](gc-cycle-let/scenario.json) | A spill can depend on a future child through let lookup. Recalculation may change the resulting values. |
| [GridCraft #5234](https://github.com/storytold/gridcraft/issues/5234) | [gc-cycle-name](gc-cycle-name/scenario.json) | A spill can depend on a future child through name lookup. Recalculation may change the resulting values. |
| [GridCraft #139](https://github.com/storytold/gridcraft/issues/139) | [gc-distance-64](gc-distance-64/scenario.json) | Clearing an obstruction 65 rows from the anchor may behave differently from clearing one 64 rows away. |
| [GridCraft #139](https://github.com/storytold/gridcraft/issues/139) | [gc-distance-65](gc-distance-65/scenario.json) | Clearing an obstruction 65 rows from the anchor may behave differently from clearing one 64 rows away. |
| [GridCraft #2480](https://github.com/storytold/gridcraft/issues/2480) | [gc-fill-crossing](gc-fill-crossing/scenario.json) | Filling formulas next to a transposed spill can leave the filled copies inconsistent with full calculation. |
| [GridCraft #4282](https://github.com/storytold/gridcraft/issues/4282) | [gc-frequency-bins](gc-frequency-bins/scenario.json) | An empty bins range can yield an extra frequency bucket. |
| [GridCraft #3952](https://github.com/storytold/gridcraft/issues/3952) | [gc-hash-errors](gc-hash-errors/scenario.json) | A spill reference may lose the original error at its anchor. |
| [GridCraft #1491](https://github.com/storytold/gridcraft/issues/1491) | [gc-hash-singleton](gc-hash-singleton/scenario.json) | A dynamic result with one matching row can still be addressed with the hash operator. |
| [GridCraft #4999](https://github.com/storytold/gridcraft/issues/4999) | [gc-name-held](gc-name-held/scenario.json) | A name retargeted in manual mode has both a dependency change and a held value to observe. |
| [GridCraft #3401](https://github.com/storytold/gridcraft/issues/3401) | [gc-self-overlap](gc-self-overlap/scenario.json) | A reference spilling back onto its input can change a child from numeric zero to text after full calculation. |
| [GridCraft #4088](https://github.com/storytold/gridcraft/issues/4088) | [gc-stack-error](gc-stack-error/scenario.json) | A one-cell error reference and a direct error expression can behave differently as a stacking argument. |
| [GridCraft #133](https://github.com/storytold/gridcraft/issues/133) | [gc-structure-move](gc-structure-move/scenario.json) | Moving or deleting an anchor can leave obsolete spill children in the grid. |
| [GridCraft #2335](https://github.com/storytold/gridcraft/issues/2335) | [gc-table-singleton](gc-table-singleton/scenario.json) | A calculated table column can accept a dynamic formula that returns only one value. |
| [GridCraft #2340](https://github.com/storytold/gridcraft/issues/2340) | [gc-unblock-shrink](gc-unblock-shrink/scenario.json) | An array blocked by a spill may stay blocked when the other array is removed. |
| [GridCraft #5294](https://github.com/storytold/gridcraft/issues/5294) | [gc-vanish-early](gc-vanish-early/scenario.json) | A text-based reference can retain a value after the spill that supplied it has shrunk. |
| [GridCraft #4469](https://github.com/storytold/gridcraft/issues/4469) | [gc-vanish-late](gc-vanish-late/scenario.json) | A text-based reference can retain a value after the spill that supplied it has shrunk. |
| [GridCraft #4469](https://github.com/storytold/gridcraft/issues/4469) | [gc-vanish-manual](gc-vanish-manual/scenario.json) | INDIRECT readers may miss invalidation when a spill goes away. |

### LibreOffice Calc reports

| Source | Scenario | What prompted the test |
|---|---|---|
| [Calc #117049](https://bugs.documentfoundation.org/show_bug.cgi?id=117049) | [lo-accumulator](lo-accumulator/scenario.json) | With one iteration an input pulse was counted twice. |
| [Calc #137927](https://bugs.documentfoundation.org/show_bug.cgi?id=137927) | [lo-angle](lo-angle/scenario.json) | An angle change failed to propagate through RADIANS to TAN. |
| [Calc #174265](https://bugs.documentfoundation.org/show_bug.cgi?id=174265) | [lo-binary](lo-binary/scenario.json) | Binary search can change when the sorted vector is multiplied by one. |
| [Calc #102851](https://bugs.documentfoundation.org/show_bug.cgi?id=102851) | [lo-break-ledger](lo-break-ledger/scenario.json) | Replacing one running balance formula with a number affected downstream formulas. |
| [Calc #111428](https://bugs.documentfoundation.org/show_bug.cgi?id=111428) | [lo-column-autocalc](lo-column-autocalc/scenario.json) | Inserting a column interrupted automatic updates. |
| [Calc #137465](https://bugs.documentfoundation.org/show_bug.cgi?id=137465) | [lo-coupon](lo-coupon/scenario.json) | YIELD switches calculation in the last coupon period. |
| [Calc #105044](https://bugs.documentfoundation.org/show_bug.cgi?id=105044) | [lo-criteria](lo-criteria/scenario.json) | SUMIF with a not-equal text criterion may treat blanks differently from an explicit empty criterion. |
| [Calc #149071](https://bugs.documentfoundation.org/show_bug.cgi?id=149071) | [lo-criteria-sheet](lo-criteria-sheet/scenario.json) | Cross-sheet SUMIFS totals were lost when just one amount changed. |
| [Calc #165389](https://bugs.documentfoundation.org/show_bug.cgi?id=165389) | [lo-decimal](lo-decimal/scenario.json) | Subtracting decimal amounts left a visible small residual. |
| [Calc #172813](https://bugs.documentfoundation.org/show_bug.cgi?id=172813) | [lo-deleted-end](lo-deleted-end/scenario.json) | Deleting the last referenced row raised a reference error in a date difference. |
| [Calc #170925](https://bugs.documentfoundation.org/show_bug.cgi?id=170925) | [lo-insert-ledger](lo-insert-ledger/scenario.json) | Inserting a transaction can leave the next balance pointing past the new row. |
| [Calc #73410](https://bugs.documentfoundation.org/show_bug.cgi?id=73410) | [lo-integer](lo-integer/scenario.json) | Rounding functions can perturb large exact integers. |
| [Calc #93328](https://bugs.documentfoundation.org/show_bug.cgi?id=93328) | [lo-loop-edit](lo-loop-edit/scenario.json) | Editing one formula in a circular chain can leave errors throughout the loop. |
| [Calc #174111](https://bugs.documentfoundation.org/show_bug.cgi?id=174111) | [lo-loop-range](lo-loop-range/scenario.json) | A feedback loop with two paths can retain one stale contribution after an edit. |
| [Calc #174111](https://bugs.documentfoundation.org/show_bug.cgi?id=174111) | [lo-loop-single](lo-loop-single/scenario.json) | A feedback loop with two paths can retain one stale contribution after an edit. |
| [Calc #174111](https://bugs.documentfoundation.org/show_bug.cgi?id=174111) | [lo-loop-split](lo-loop-split/scenario.json) | A feedback loop with two paths can retain one stale contribution after an edit. |
| [Calc #172989](https://bugs.documentfoundation.org/show_bug.cgi?id=172989) | [lo-manual-arrays](lo-manual-arrays/scenario.json) | Array formulas were reported to update with automatic calculation disabled. |
| [Calc #147669](https://bugs.documentfoundation.org/show_bug.cgi?id=147669) | [lo-match-type](lo-match-type/scenario.json) | A number stored as text gave different exact MATCH results for constants and ranges. |
| [Calc #167439](https://bugs.documentfoundation.org/show_bug.cgi?id=167439) | [lo-match-wildcard](lo-match-wildcard/scenario.json) | Inline and referenced lookup vectors behaved differently in wildcard tests. |
| [Calc #100637](https://bugs.documentfoundation.org/show_bug.cgi?id=100637) | [lo-nested-if](lo-nested-if/scenario.json) | A scalar condition inside an array IF led to a different result. |
| [Calc #97529](https://bugs.documentfoundation.org/show_bug.cgi?id=97529) | [lo-omitted](lo-omitted/scenario.json) | A trailing argument separator changes sample standard deviation. |
| [Calc #120660](https://bugs.documentfoundation.org/show_bug.cgi?id=120660) | [lo-paste-4](lo-paste-4/scenario.json) | Copying only the inputs of a row gave different recalculation from copying its total too. |
| [Calc #120660](https://bugs.documentfoundation.org/show_bug.cgi?id=120660) | [lo-paste-5](lo-paste-5/scenario.json) | Copying only the inputs of a row gave different recalculation from copying its total too. |
| [Calc #104711](https://bugs.documentfoundation.org/show_bug.cgi?id=104711) | [lo-relative-end](lo-relative-end/scenario.json) | A relative name used as a range endpoint should follow a total row when a new row is inserted above it. |
| [Calc #174266](https://bugs.documentfoundation.org/show_bug.cgi?id=174266) | [lo-row-recurrence](lo-row-recurrence/scenario.json) | A forward recurrence with a same-row MIN range gave a bad result during load. |
| [Calc #166203](https://bugs.documentfoundation.org/show_bug.cgi?id=166203) | [lo-sum-holes](lo-sum-holes/scenario.json) | A blank replaced by zero changed the low bits of a mixed-sign sum. |

### GitHub Gists

| Source | Scenario | What prompted the test |
|---|---|---|
| [jravier / Deferred arguments](https://gist.github.com/jravier/d4474baa11d4439f9962767ccee2933a) | [gist-branch-defer](gist-branch-defer/scenario.json) | A zero-argument LAMBDA can delay producing a value. |
| [jravier / Conditional evaluation](https://gist.github.com/jravier/d4474baa11d4439f9962767ccee2933a) | [gist-branch-error](gist-branch-error/scenario.json) | IF, IFS and SWITCH have different evaluation strategies. |
| [jravier / AND and OR](https://gist.github.com/jravier/d4474baa11d4439f9962767ccee2933a) | [gist-branch-logical](gist-branch-logical/scenario.json) | A decisive first logical argument need not suppress an error in a later argument. |
| [teleksterling / IfOmitted](https://gist.github.com/teleksterling/b1e7e130d0cfa5d110fbf1f9c959eb5c) | [gist-omitted-forward](gist-omitted-forward/scenario.json) | A helper LAMBDA can implement defaults for an omitted argument. |
| [teleksterling / IfOmitted](https://gist.github.com/teleksterling/b1e7e130d0cfa5d110fbf1f9c959eb5c) | [gist-omitted-slot](gist-omitted-slot/scenario.json) | A missing argument can be detected independently from its fallback. |
| [snth / Recursive closures](https://gist.github.com/snth/03a3622f5eaab58fb120520cf3d0e91e) | [gist-recur-capture](gist-recur-capture/scenario.json) | Inline recursion uses a function value passed as an argument. |
| [snth / Passing a function to itself](https://gist.github.com/snth/03a3622f5eaab58fb120520cf3d0e91e) | [gist-recur-inline](gist-recur-inline/scenario.json) | A recursive function can receive itself as an explicit argument. |
| [snth / Passing a function to itself](https://gist.github.com/snth/03a3622f5eaab58fb120520cf3d0e91e) | [gist-recur-named](gist-recur-named/scenario.json) | A recursive function can receive itself as an explicit argument. |
| [over40dev / Recursive text cleaning](https://gist.github.com/over40dev/eaea8298d2491bf5f0bd438198bec117) | [gist-replace-chain](gist-replace-chain/scenario.json) | An empty entry can terminate repeated substitutions using a table. |
| [licht1stein / Row lookup](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-row-search](gist-row-search/scenario.json) | BYROW can run an independent search in each row. |
| [licht1stein / Running totals](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-scan-direction](gist-scan-direction/scenario.json) | A running total depends on the order of the input array. |
| [licht1stein / Running totals](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-scan-gap](gist-scan-gap/scenario.json) | SCAN retains intermediate totals as a running array. |
| [licht1stein / Running totals](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-scan-minus](gist-scan-minus/scenario.json) | A running total exposes intermediate results of an accumulation. |
| [licht1stein / Running totals](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-scan-plus](gist-scan-plus/scenario.json) | A running total exposes intermediate results of an accumulation. |
| [licht1stein / Running totals](https://gist.github.com/licht1stein/75212f44da8197d52f7aed76ea04c1d6) | [gist-scan-sum](gist-scan-sum/scenario.json) | A running total exposes intermediate results of an accumulation. |
| [pbartxl / Deferred arrays of combinations](https://gist.github.com/pbartxl/0253416c8b83f4235ce381ca5bc711d9) | [gist-thunk-make](gist-thunk-make/scenario.json) | An array of zero-argument functions can hold results of unequal size until one is called. |
| [pbartxl / Deferred arrays of combinations](https://gist.github.com/pbartxl/0253416c8b83f4235ce381ca5bc711d9) | [gist-thunk-map](gist-thunk-map/scenario.json) | An array of zero-argument functions can hold results of unequal size until one is called. |
| [pbartxl / Deferred arrays of combinations](https://gist.github.com/pbartxl/0253416c8b83f4235ce381ca5bc711d9) | [gist-thunk-wrap](gist-thunk-wrap/scenario.json) | A function can wrap an already computed array in a zero-argument function for later selection. |
| [lfrobert / Cleaning nonbreaking spaces](https://gist.github.com/lfrobert/d088f64a3748af421f0364016cd385f0) | [gist-whitespace](gist-whitespace/scenario.json) | Substituting a normal space before trimming changes how nonbreaking spaces collapse. |

### Creator posts

| Source | Scenario | What prompted the test |
|---|---|---|
| [Mark Proctor / Using range functions in Excel](https://www.icaew.com/technical/technology/excel-community/excel-community-articles/2025/using-range-functions-in-excel) | [creator-endpoint-index](creator-endpoint-index/scenario.json) | A function returning a reference can form one end of a range. |
| [Mark Proctor / Using range functions in Excel](https://www.icaew.com/technical/technology/excel-community/excel-community-articles/2025/using-range-functions-in-excel) | [creator-endpoint-indirect](creator-endpoint-indirect/scenario.json) | A function returning a reference can form one end of a range. |
| [Mark Proctor / Using range functions in Excel](https://www.icaew.com/technical/technology/excel-community/excel-community-articles/2025/using-range-functions-in-excel) | [creator-endpoint-offset](creator-endpoint-offset/scenario.json) | A function returning a reference can form one end of a range. |
| [Excel Off The Grid / Intersection operator](https://exceloffthegrid.com/cell-ranges-basic-things-99-users-dont-know/) | [creator-intersect-spill](creator-intersect-spill/scenario.json) | A space between references selects their common cells. |
| [Dave Bruns / Why some Excel functions won’t spill](https://exceljet.net/articles/why-some-excel-functions-wont-spill) | [creator-lift-edate](creator-lift-edate/scenario.json) | A unary plus can make EDATE spill where a range alone returns an error. |
| [Dave Bruns / Why some Excel functions won’t spill](https://exceljet.net/articles/why-some-excel-functions-wont-spill) | [creator-lift-eomonth](creator-lift-eomonth/scenario.json) | A unary plus can make EOMONTH spill where a range alone returns an error. |
| [Exceljet / Pairwise lifting](https://exceljet.net/glossary/pairwise-lifting) | [creator-lift-pair](creator-lift-pair/scenario.json) | When two arrays are supplied together, their elements can be paired by position. |
| [Dave Bruns / Running balance](https://exceljet.net/formulas/running-balance-with-debits-and-credits) | [creator-scan-balance](creator-scan-balance/scenario.json) | SCAN can take SUM as a function or use a two-argument LAMBDA to accumulate changes. |
| [Dave Bruns / Split comma-separated values](https://exceljet.net/formulas/split-comma-separated-values-to-multiple-columns) | [creator-split-ragged](creator-split-ragged/scenario.json) | Applying TEXTSPLIT across a range and stacking individual splits can give different results. |
| [Excel Off The Grid / SUMIFS with arrays](https://exceloffthegrid.com/sumifs-with-arrays/) | [creator-sumifs-memory](creator-sumifs-memory/scenario.json) | INDEX applied to an in-memory stack may lose the range required by SUMIFS. |
| [Excel Off The Grid / SUMIFS with arrays](https://exceloffthegrid.com/sumifs-with-arrays/) | [creator-sumifs-spill](creator-sumifs-spill/scenario.json) | INDEX can return a range from a spill where CHOOSECOLS returns values. |
| [My Online Training Hub / TOCOL](https://www.myonlinetraininghub.com/excel-functions/excel-tocol-function) | [creator-tocol-columns](creator-tocol-columns/scenario.json) | TOCOL can skip blanks and errors and scan by row or by column. |
| [My Online Training Hub / TOCOL](https://www.myonlinetraininghub.com/excel-functions/excel-tocol-function) | [creator-tocol-rows](creator-tocol-rows/scenario.json) | TOCOL can skip blanks and errors and scan by row or by column. |
| [Dave Bruns / TRIMRANGE](https://exceljet.net/functions/trimrange-function) | [creator-trim-edges](creator-trim-edges/scenario.json) | Outer empty rows and columns can be trimmed independently. |
| [Dave Bruns / TRIMRANGE](https://exceljet.net/functions/trimrange-function) | [creator-trim-ref](creator-trim-ref/scenario.json) | Trimming can express a dynamic reference as the occupied region changes. |
| [Excel Off The Grid / Union operator](https://exceloffthegrid.com/cell-ranges-basic-things-99-users-dont-know/) | [creator-union-overlap](creator-union-overlap/scenario.json) | A comma inside an extra pair of parentheses joins references into one argument. |
| [Excel Off The Grid / Advanced dynamic array techniques](https://exceloffthegrid.com/advanced-dynamic-array-formula-techniques/) | [creator-unique-totals](creator-unique-totals/scenario.json) | Distinct keys can drive per-key totals through a spill reference or inside one formula. |

## Other implementation sources

The source links describe the reported behaviour. Each scenario describes the
independent workbook and the changes made to it. The adjacent `excel.json`
contains the Excel readings, beginning with state 0 at open.

| Report | Scenario | What prompted the test |
|---|---|---|
| [ClosedXML #2920](https://github.com/ClosedXML/ClosedXML/issues/2920) | [other-cx-binomial](other-cx-binomial/scenario.json) | A binomial probability can be representable even when the separate combination overflows. |
| [ClosedXML #2866](https://github.com/ClosedXML/ClosedXML/issues/2866) | [other-cx-delete-first](other-cx-delete-first/scenario.json) | A named range may incorrectly include the preceding row when its first row is deleted. |
| [ClosedXML #2920](https://github.com/ClosedXML/ClosedXML/issues/2920) | [other-cx-leap-year](other-cx-leap-year/scenario.json) | Actual/actual YEARFRAC and US 30/360 can differ at leap-year and February endpoints. |
| [ClosedXML #2757](https://github.com/ClosedXML/ClosedXML/issues/2757) | [other-cx-name-shift](other-cx-name-shift/scenario.json) | Names below an inserted or deleted row may continue pointing at the original addresses. |
| [ClosedXML #2920](https://github.com/ClosedXML/ClosedXML/issues/2920) | [other-cx-search](other-cx-search/scenario.json) | A star inside a SEARCH pattern may accidentally require a match up to the end of the input. |
| [ClosedXML #2920](https://github.com/ClosedXML/ClosedXML/issues/2920) | [other-cx-text-limit](other-cx-text-limit/scenario.json) | A plain numeric format can be affected by the maximum date serial. |
| [EPPlus #2679](https://github.com/EPPlusSoftware/EPPlus/issues/2679) | [other-ep-blank-pair](other-ep-blank-pair/scenario.json) | MAXIFS and MINIFS may pair values with the wrong criteria when one column contains gaps. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-conditional-guard](other-ep-conditional-guard/scenario.json) | An apparent circular reference may depend on whether a condition actually selects the self-referencing cell. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-conditional-sumif](other-ep-conditional-sumif/scenario.json) | An apparent circular reference may depend on whether a condition actually selects the self-referencing cell. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-conditional-sumifs](other-ep-conditional-sumifs/scenario.json) | An apparent circular reference may depend on whether a condition actually selects the self-referencing cell. |
| [EPPlus #2684](https://github.com/EPPlusSoftware/EPPlus/issues/2684) | [other-ep-direct-coercion](other-ep-direct-coercion/scenario.json) | Logical values, numeric text and omitted arguments may contribute differently as references and as direct arguments. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-excluded-average](other-ep-excluded-average/scenario.json) | A conditional aggregate can include its own cell in the result range without selecting that row. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-excluded-entry](other-ep-excluded-entry/scenario.json) | A candidate cycle in SUMIF may depend on the selected rows. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-excluded-short](other-ep-excluded-short/scenario.json) | A conditional aggregate can include its own cell in the result range without selecting that row. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-excluded-sumif](other-ep-excluded-sumif/scenario.json) | A conditional aggregate can include its own cell in the result range without selecting that row. |
| [EPPlus #1687](https://github.com/EPPlusSoftware/EPPlus/issues/1687) | [other-ep-excluded-sumifs](other-ep-excluded-sumifs/scenario.json) | A conditional aggregate can include its own cell in the result range without selecting that row. |
| [EPPlus #2683](https://github.com/EPPlusSoftware/EPPlus/issues/2683) | [other-ep-index-zero](other-ep-index-zero/scenario.json) | With a zero index on one axis, an invalid position on the other can read outside the specified array. |
| [EPPlus #2329](https://github.com/EPPlusSoftware/EPPlus/issues/2329) | [other-ep-lambda-link](other-ep-lambda-link/scenario.json) | A dependent of a LAMBDA expression can produce an unexpected result when evaluated again. |
| [EPPlus #2459](https://github.com/EPPlusSoftware/EPPlus/issues/2459) | [other-ep-multi-average](other-ep-multi-average/scenario.json) | Multiple criteria ranges can produce an incorrect dependency chain or apparent circular reference. |
| [EPPlus #2459](https://github.com/EPPlusSoftware/EPPlus/issues/2459) | [other-ep-multi-count](other-ep-multi-count/scenario.json) | A conditional count with more than one criteria range may fail to update all its dependencies. |
| [EPPlus #2459](https://github.com/EPPlusSoftware/EPPlus/issues/2459) | [other-ep-multi-sum](other-ep-multi-sum/scenario.json) | Multiple criteria ranges can produce an incorrect dependency chain or apparent circular reference. |
| [EPPlus #2490](https://github.com/EPPlusSoftware/EPPlus/issues/2490) | [other-ep-name-left](other-ep-name-left/scenario.json) | A name on the left of a comparison against a range may be read before its formula target. |
| [EPPlus #2700](https://github.com/EPPlusSoftware/EPPlus/issues/2700) | [other-ep-percent](other-ep-percent/scenario.json) | A postfix percent sign on a range may bind to the endpoint instead of the range. |
| [EPPlus #2680](https://github.com/EPPlusSoftware/EPPlus/issues/2680) | [other-ep-round-multiple](other-ep-round-multiple/scenario.json) | A decimal significance can yield a rounded value that is not the expected multiple. |
| [EPPlus #2674](https://github.com/EPPlusSoftware/EPPlus/issues/2674) | [other-ep-signed-criteria](other-ep-signed-criteria/scenario.json) | A comparison against a negative number or a decimal without a leading zero may silently miss matches. |
| [EPPlus #2685](https://github.com/EPPlusSoftware/EPPlus/issues/2685) | [other-ep-singleton](other-ep-singleton/scenario.json) | A one-cell reference may behave differently from an explicit one-cell range in matrix and lookup functions. |
| [Excelize #2574](https://github.com/qax-os/excelize/issues/2574) | [other-ex-digit-id](other-ex-digit-id/scenario.json) | Digit-only text identifiers can disappear from SUMIFS results. |
| [Excelize #2556](https://github.com/qax-os/excelize/issues/2556) | [other-ex-inverse-tail](other-ex-inverse-tail/scenario.json) | Inverse chi-square and gamma functions can produce inaccurate values for large shape parameters. |
| [Excelize #2590](https://github.com/qax-os/excelize/issues/2590) | [other-ex-mixed-criteria](other-ex-mixed-criteria/scenario.json) | An ordered number criterion can unexpectedly include logical or text values. |
| [Excelize #2564](https://github.com/qax-os/excelize/issues/2564) | [other-ex-round-zero](other-ex-round-zero/scenario.json) | FLOOR and CEILING can disagree about the sign or zero value of the significance. |
| [Excelize #2597](https://github.com/qax-os/excelize/issues/2597) | [other-ex-sample-gaps](other-ex-sample-gaps/scenario.json) | F.TEST and Z.TEST can count empty cells as zero observations. |
| [Excelize #2554](https://github.com/qax-os/excelize/issues/2554) | [other-ex-unicode](other-ex-unicode/scenario.json) | UNICHAR can erroneously reject all code points above the start of the surrogate range. |
| [Excelize #2416](https://github.com/qax-os/excelize/issues/2416) | [other-ex-value-blank](other-ex-value-blank/scenario.json) | A reference to a blank cell can be confused with an empty string in VALUE. |
| [Formula.js #162](https://github.com/formulajs/formulajs/issues/162) | [other-fj-month-clip](other-fj-month-clip/scenario.json) | EDATE can roll past a short target month instead of clipping to its last day. |
| [Formula.js #228](https://github.com/formulajs/formulajs/issues/228) | [other-fj-negative-half](other-fj-negative-half/scenario.json) | Negative half values may round toward zero. |
| [Formula.js #269](https://github.com/formulajs/formulajs/issues/269) | [other-fj-signed-mod](other-fj-signed-mod/scenario.json) | A negative number or divisor can produce a remainder with the wrong sign, including at exact multiples. |
| [HyperFormula #1963](https://github.com/handsontable/hyperformula/issues/1963) | [other-hf-annuity](other-hf-annuity/scenario.json) | RATE can converge to a root close to minus one for advance payments and zero future value. |
| [HyperFormula #1744](https://github.com/handsontable/hyperformula/issues/1744) | [other-hf-formula-held](other-hf-formula-held/scenario.json) | FORMULATEXT may miss a formula edit. |
| [HyperFormula #1744](https://github.com/handsontable/hyperformula/issues/1744) | [other-hf-formula-text](other-hf-formula-text/scenario.json) | A FORMULATEXT reader can stay stale after its target formula changes. |
| [HyperFormula #1746](https://github.com/handsontable/hyperformula/issues/1746) | [other-hf-half](other-hf-half/scenario.json) | A quotient just below a half can compare as a half yet round down. |
| [HyperFormula #1958](https://github.com/handsontable/hyperformula/issues/1958) | [other-hf-mixed-ends](other-hf-mixed-ends/scenario.json) | ROWS and COLUMNS can give the wrong extent when an absolute endpoint is mixed with a relative endpoint. |
| [HyperFormula #1501](https://github.com/handsontable/hyperformula/issues/1501) | [other-hf-named-init](other-hf-named-init/scenario.json) | An initialized named expression can respond to a first write but miss a replacement. |
| [IronCalc #2040](https://github.com/ironcalc/IronCalc/issues/2040) | [other-ic-indirect-name](other-ic-indirect-name/scenario.json) | INDIRECT can resolve a cell address but fail on the name of the same range. |
| [IronCalc #1834](https://github.com/ironcalc/IronCalc/issues/1834) | [other-ic-name-column](other-ic-name-column/scenario.json) | A column insertion can split a direct reference from an equivalent named reference. |
| [IronCalc #1888](https://github.com/ironcalc/IronCalc/issues/1888) | [other-ic-range-delete](other-ic-range-delete/scenario.json) | Deleting one endpoint of a range can break the reference instead of shrinking it. |
| [IronCalc #1818](https://github.com/ironcalc/IronCalc/issues/1818) | [other-ic-short-sum](other-ic-short-sum/scenario.json) | SUMIF and AVERAGEIF can read beyond the written end of a short result range. |
| [IronCalc #1981](https://github.com/ironcalc/IronCalc/issues/1981) | [other-ic-sum-pairs](other-ic-sum-pairs/scenario.json) | A missing or text member can change whether a pair contributes to a squared sum. |
| [IronCalc #1818](https://github.com/ironcalc/IronCalc/issues/1818) | [other-ic-tail](other-ic-tail/scenario.json) | Trailing blanks can change the answer of an approximate lookup. |
| [formulas #182](https://github.com/vinci1it2000/formulas/issues/182) | [other-pf-index-left](other-pf-index-left/scenario.json) | An INDEX reference on the left of the colon can start the range at the wrong cell. |
| [formulas #188](https://github.com/vinci1it2000/formulas/issues/188) | [other-pf-random-reuse](other-pf-random-reuse/scenario.json) | Separate RAND calls can incorrectly share a result. |
| [Apache POI / Bug 65059 / criteria arrays](https://www.mail-archive.com/dev%40poi.apache.org/msg45578.html) | [other-poi-array-criteria](other-poi-array-criteria/scenario.json) | A criteria range can ask for a whole array of answers, including inside another aggregation. |
| [Apache POI / Bug 65059 / criteria arrays](https://www.mail-archive.com/dev%40poi.apache.org/msg45578.html) | [other-poi-array-grid](other-poi-array-grid/scenario.json) | An array in a criterion slot can produce multiple conditional results. |
| [Apache POI / Element-wise IF in SUMPRODUCT](https://www.mail-archive.com/dev%40poi.apache.org/msg45575.html) | [other-poi-array-if](other-poi-array-if/scenario.json) | An IF feeding SUMPRODUCT can be evaluated once instead of per element. |
| [Apache POI / Bug 69878 / COUNTIF punctuation](https://www.mail-archive.com/dev%40poi.apache.org/msg43244.html) | [other-poi-pattern](other-poi-pattern/scenario.json) | A literal plus or backslash can change how a COUNTIF pattern is interpreted. |
| [Apache POI / Unary minus and powers](https://www.mail-archive.com/dev%40poi.apache.org/msg45450.html) | [other-poi-power](other-poi-power/scenario.json) | Negation binds before exponentiation and negative bases require care with fractional powers. |
| [Pycel #148](https://github.com/dgorissen/pycel/issues/148) | [other-py-gaps](other-py-gaps/scenario.json) | Text MATCH in approximate mode can return a different position when blank keys separate sorted values. |
| [Pycel #105](https://github.com/dgorissen/pycel/issues/105) | [other-py-negate](other-py-negate/scenario.json) | Consecutive unary operators may bind in the wrong order. |
| [Pycel #111](https://github.com/dgorissen/pycel/issues/111) | [other-py-year-end](other-py-year-end/scenario.json) | US 30/360 can assign an incorrect fraction at a year-end boundary. |
| [Univer #7305](https://github.com/dream-num/univer/issues/7305) | [other-uf-delete-other](other-uf-delete-other/scenario.json) | Deleting rows on another sheet can move formulas without adjusting their references. |
| [Univer #7566](https://github.com/dream-num/univer/issues/7566) | [other-uf-offset-left](other-uf-offset-left/scenario.json) | A negative OFFSET height or width can extend backwards from the anchor. |
| [Univer #7566](https://github.com/dream-num/univer/issues/7566) | [other-uf-offset-up](other-uf-offset-up/scenario.json) | A negative OFFSET height or width can extend backwards from the anchor. |
| [Univer #8186](https://github.com/dream-num/univer/issues/8186) | [other-uf-replace-reader](other-uf-replace-reader/scenario.json) | A replaced reference formula can receive an old result. |
| [Univer #8576](https://github.com/dream-num/univer/issues/8576) | [other-uf-tiny-erf](other-uf-tiny-erf/scenario.json) | ERF can lose most significant digits for very small inputs. |
| [Univer #8576](https://github.com/dream-num/univer/issues/8576) | [other-uf-tiny-round](other-uf-tiny-round/scenario.json) | Very small nonzero values can be treated as zero by ROUNDUP and CEILING. |

## Sources for the 48 new workbooks

The source is the starting point for each experiment. The last column counts
formula values that differed across all states, including downstream cells.

| Source | Workbook | Experiment | Differences |
|---|---|---|---:|
| [Dave Bruns, Exceljet / AGGREGATE options](https://exceljet.net/functions/aggregate-function) | [creator-aggregate-array](creator-aggregate-array/scenario.json) | Contrast an intact reference with a calculated array and a spill containing the same values. Change which item is largest. | 0 |
| [Dave Bruns, Exceljet / AGGREGATE options](https://exceljet.net/functions/aggregate-function) | [creator-aggregate-name](creator-aggregate-name/scenario.json) | Compare outer AGGREGATE options with a named inner SUBTOTAL. Change only the inner expression to an AGGREGATE. | 21 |
| [Dave Bruns, Exceljet / AGGREGATE options](https://exceljet.net/functions/aggregate-function) | [creator-aggregate-nested](creator-aggregate-nested/scenario.json) | Toggle an inner aggregate between option sets and introduce an error. Check both the nested result and each outer option. | 0 |
| [Dave Bruns, Exceljet / XLOOKUP and empty results](https://exceljet.net/formulas/xlookup-return-blank-if-blank) | [creator-lookup-empty](creator-lookup-empty/scenario.json) | Replace a true blank with zero, empty text and FALSE. Compare type tests before and after binding the lookup. | 0 |
| [Dave Bruns, Exceljet / Nested XLOOKUP](https://exceljet.net/formulas/xlookup-rearrange-columns) | [creator-lookup-permute](creator-lookup-permute/scenario.json) | Reverse and duplicate requested headers, miss a header, then change the selected row. | 0 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-alias](creator-subtotal-alias/scenario.json) | Reach the nested subtotal through two names and a wrapper. Compare a counted range and several subtotal functions. | 28 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-direct](creator-subtotal-direct/scenario.json) | Use the identical inner expression directly in the cell. Keep inputs, readers and all operations identical to the named case. | 0 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-lambda](creator-subtotal-lambda/scenario.json) | Compare a named function that performs the inner subtotal with the same function declared in the cell. | 7 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-name](creator-subtotal-name/scenario.json) | Keep just one name and one outer subtotal. Hold the name in place across edits and rebuilds. SUM is the control. | 7 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-reader](creator-subtotal-reader/scenario.json) | Compare a direct inner subtotal with an alias, a formula returning its value and a name that computes the same subtotal. | 9 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-replace](creator-subtotal-replace/scenario.json) | Change only the inner function, leaving its value unchanged. A total that tracks values alone can stay stale. | 0 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-retarget](creator-subtotal-retarget/scenario.json) | Change only the name definition between SUM and SUBTOTAL, with identical arguments and values. | 5 |
| [Dave Bruns, Exceljet / SUBTOTAL](https://exceljet.net/functions/subtotal-function) | [creator-subtotal-wrapped](creator-subtotal-wrapped/scenario.json) | Wrap the inner subtotal in arithmetic, an inactive branch, IFERROR and LET. Every inner result equals five. | 0 |
| [squeuei / Cartesian product](https://gist.github.com/squeuei/6fa8ef4ce2783ea7ada4c0a21f0fd394) | [gist-cross-order](gist-cross-order/scenario.json) | Compare row and column order with blanks and an error in one vector. | 0 |
| [squeuei / Cartesian product](https://gist.github.com/squeuei/6fa8ef4ce2783ea7ada4c0a21f0fd394) | [gist-cross-split](gist-cross-split/scenario.json) | Stack split pairs from a Cartesian product. Add and remove a delimiter within a key to change the width and padding. | 0 |
| [RackofLambda / Scanning rows and columns](https://gist.github.com/RackofLambda/8c38a707b1194825069bb8a780600ce4) | [gist-scan-cancel](gist-scan-cancel/scenario.json) | Vary the cancellation point and compare intermediate values from a named function and a LAMBDA with the same SUM call. | 0 |
| [RackofLambda / Scanning rows and columns](https://gist.github.com/RackofLambda/8c38a707b1194825069bb8a780600ce4) | [gist-scan-no-seed](gist-scan-no-seed/scenario.json) | Use multiplication to distinguish a missing seed from zero and one. Compare a blank, a formula returning empty text and zero. | 0 |
| [RackofLambda / Scanning rows and columns](https://gist.github.com/RackofLambda/8c38a707b1194825069bb8a780600ce4) | [gist-scan-place](gist-scan-place/scenario.json) | Encode visit order as digits. Edit just the second column, then clear the first value. | 0 |
| [ncalm / Fibonacci-like sequences](https://gist.github.com/ncalm/a57db4074fdf318d49f2bfb9b5ca78ee) | [gist-stack-block](gist-stack-block/scenario.json) | Expand into a blocker, edit a seed while blocked and clear the obstacle. Follow both the last term and the total. | 0 |
| [ncalm / Fibonacci-like sequences](https://gist.github.com/ncalm/a57db4074fdf318d49f2bfb9b5ca78ee) | [gist-stack-recurrence](gist-stack-recurrence/scenario.json) | Reduce the step count to zero and restore it. Check that a failed sequence releases the former spill children. | 0 |
| [ClosedXML #1741](https://github.com/ClosedXML/ClosedXML/issues/1741) | [other-cx-count-header](other-cx-count-header/scenario.json) | Replace the header with text digits, a logical value and a number. Compare a whole column with a bounded range. | 0 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-count-self-first](other-ep-count-self-first/scenario.json) | Put the excluding criterion first. Include a formula returning empty text, then edit a matched and an unmatched column. | 10 |
| [EPPlus #2118](https://github.com/EPPlusSoftware/EPPlus/issues/2118) | [other-ep-count-self-last](other-ep-count-self-last/scenario.json) | Put the excluding criterion last. Include a formula returning empty text, then edit a matched and an unmatched column. | 0 |
| [EPPlus #2686](https://github.com/EPPlusSoftware/EPPlus/issues/2686) | [other-ep-empty-address](other-ep-empty-address/scenario.json) | Swap an empty three-row address for one cell, an invalid address and back. Test reference identity separately from content. | 0 |
| [EPPlus #2686](https://github.com/EPPlusSoftware/EPPlus/issues/2686) | [other-ep-indirect-spill](other-ep-indirect-spill/scenario.json) | Change a reference between a plain range, a spill and its anchor, then shrink the source and remove its formula. | 0 |
| [EPPlus #2643](https://github.com/EPPlusSoftware/EPPlus/issues/2643) | [other-ep-large-integer](other-ep-large-integer/scenario.json) | Compare an entered number and a literal in an array with the same integer part. Test both signs and half steps. | 0 |
| [EPPlus #2606](https://github.com/EPPlusSoftware/EPPlus/issues/2606) | [other-ep-name-scope](other-ep-name-scope/scenario.json) | Change a shared argument, calculate the caller sheet first, and compare both evaluation orders with an inline expression. | 0 |
| [EPPlus #2101](https://github.com/EPPlusSoftware/EPPlus/issues/2101) | [other-ep-range-expand](other-ep-range-expand/scenario.json) | Edit an indirect precedent of the implicit third cell. Change its formula, then select a different row. | 0 |
| [EPPlus #2101](https://github.com/EPPlusSoftware/EPPlus/issues/2101) | [other-ep-range-partial](other-ep-range-partial/scenario.json) | Calculate the short and long SUMIFs together with their precedents, then in row order to expose when each result becomes current. | 0 |
| [EPPlus #2686](https://github.com/EPPlusSoftware/EPPlus/issues/2686) | [other-ep-relative-address](other-ep-relative-address/scenario.json) | Move a relative R1C1 formula by copying it and check both the current target and a second calculation in manual mode. | 0 |
| [EPPlus #2358](https://github.com/EPPlusSoftware/EPPlus/issues/2358) | [other-ep-spill-branch](other-ep-spill-branch/scenario.json) | One edit switches IF branches and resizes both an upstream and a downstream spill. Read a child that disappears. | 0 |
| [EPPlus #2358](https://github.com/EPPlusSoftware/EPPlus/issues/2358) | [other-ep-spill-branch-manual](other-ep-spill-branch-manual/scenario.json) | Calculate the branch before the producer, then calculate both and observe the dependent array. | 0 |
| [EPPlus #2234](https://github.com/EPPlusSoftware/EPPlus/issues/2234) | [other-ep-spill-child-range](other-ep-spill-child-range/scenario.json) | Select only a future spill child for range calculation. Repeat after it becomes a child, and after reducing the height. | 0 |
| [EPPlus #2234](https://github.com/EPPlusSoftware/EPPlus/issues/2234) | [other-ep-spill-row-major](other-ep-spill-row-major/scenario.json) | Calculate only the producer, then one reader and finally their sum. Compare growth with shrinkage under manual calculation. | 0 |
| [EPPlus #2341](https://github.com/EPPlusSoftware/EPPlus/issues/2341) | [other-ep-spill-two-hop](other-ep-spill-two-hop/scenario.json) | Make the new child of one spill control the size of a second spill. Compare direct, indirect and spill readers of its tail. | 0 |
| [EPPlus #2643](https://github.com/EPPlusSoftware/EPPlus/issues/2643) | [other-ep-step-neighbor](other-ep-step-neighbor/scenario.json) | Perturb a decimal multiple by powers of two. Test both signs of the offset and compare the MATH variants. | 0 |
| [Frostbyrne / formula-conformance HF-4](https://github.com/Frostbyrne/formula-conformance/blob/c98bd3914b787c09f5343bc0058c68c483cf8973/findings/bugs.json) | [other-fc-fraction](other-fc-fraction/scenario.json) | Bind the same fractional argument to a start position, decimal places and a month offset, including negative values. | 0 |
| [Frostbyrne / formula-conformance SC-7](https://github.com/Frostbyrne/formula-conformance/blob/c98bd3914b787c09f5343bc0058c68c483cf8973/findings/bugs.json) | [other-fc-round-edge](other-fc-round-edge/scenario.json) | Approach a positive then negative integer from both sides by a power of two and compare directed and ordinary rounding. | 0 |
| [Frostbyrne / formula-conformance IC-1](https://github.com/Frostbyrne/formula-conformance/blob/c98bd3914b787c09f5343bc0058c68c483cf8973/findings/bugs.json) | [other-fc-shift-variance](other-fc-shift-variance/scenario.json) | Shift an asymmetric sample by an exact power of two and compare with the unshifted calculation at each scale. | 0 |
| [Frostbyrne / formula-conformance IC-6](https://github.com/Frostbyrne/formula-conformance/blob/c98bd3914b787c09f5343bc0058c68c483cf8973/findings/bugs.json) | [other-fc-tiny-rate](other-fc-tiny-rate/scenario.json) | Step down through the spacing of doubles near one, then change sign. Compare payments at the beginning and the end of the period. | 0 |
| [hyperformula #1029](https://github.com/handsontable/hyperformula/issues/1029) | [other-hf-logical-key](other-hf-logical-key/scenario.json) | Use powers of two to reveal exactly which logical, numeric or text criteria matched. | 0 |
| [hyperformula #1029](https://github.com/handsontable/hyperformula/issues/1029) | [other-hf-logical-spill](other-hf-logical-spill/scenario.json) | Compare array criteria evaluated directly, through a spill and by MAP. Change the type of just one key. | 0 |
| [IronCalc #1789](https://github.com/ironcalc/IronCalc/issues/1789) | [other-ic-lookup-column](other-ic-lookup-column/scenario.json) | Transpose the search direction. Edit only the returned second row, clear the chosen key and recover. | 0 |
| [IronCalc #1789](https://github.com/ironcalc/IronCalc/issues/1789) | [other-ic-lookup-endpoint](other-ic-lookup-endpoint/scenario.json) | Use a returned row as a range endpoint and compare a direct SUM with a SUM through the spill. | 0 |
| [IronCalc #1789](https://github.com/ironcalc/IronCalc/issues/1789) | [other-ic-lookup-row](other-ic-lookup-row/scenario.json) | Switch between duplicate matches, a scalar fallback and a two-cell row. Compare the spill reader and a direct child reference. | 0 |
| [PhpSpreadsheet #707](https://github.com/PHPOffice/PhpSpreadsheet/issues/707) | [other-php-average-anchor](other-php-average-anchor/scenario.json) | Use a single-cell average range beside a full-size control. Change a selected cell outside the explicit address, then an excluded cell. | 0 |
| [PhpSpreadsheet #707](https://github.com/PHPOffice/PhpSpreadsheet/issues/707) | [other-php-average-manual](other-php-average-manual/scenario.json) | After an out-of-range edit compare ordinary calculation with a targeted recalculation of the two averages. | 0 |
| [PhpSpreadsheet #707](https://github.com/PHPOffice/PhpSpreadsheet/issues/707) | [other-php-average-shift](other-php-average-shift/scenario.json) | Insert a row inside the criteria and data ranges, populate it, then delete a different entry. | 0 |

### Counts that follow cells they do not name, and arrays that meet

An independent review of the engine asked these. Excel's COUNTBLANK over blank rows, and DCOUNT over rows below the data, follow what other cells of the sheet hold, and keep their result until everything is calculated.

| Workbook | What Excel does |
|---|---|
| [outside-countblank](outside-countblank/scenario.json) | A number beside or below the counted cells changes the count at the next full calculation only. After a counted cell is cleared the count differs from the one of a full calculation, and DNA Calc gives the latter at once. |
| [outside-dcount](outside-dcount/scenario.json) | The same for DCOUNT. A formula that names the cell too gets the new count at once. |
| [trialmeet-grows](trialmeet-grows/scenario.json) | In a trial with a blank the array fills the input cell, and with a number there it is `#SPILL!`. |
| [trialmeet-blocker](trialmeet-blocker/scenario.json), [trialmeet-boxed](trialmeet-boxed/scenario.json), [trialmeet-subtotals](trialmeet-subtotals/scenario.json), [trialmeet-two-spills](trialmeet-two-spills/scenario.json) | Each asks for a trial and then enters the same value. |
| [twospills-open](twospills-open/scenario.json), [twospills-open-turned](twospills-open-turned/scenario.json), [twospills-down-last](twospills-down-last/scenario.json), [twospills-right-last](twospills-right-last/scenario.json), [twospills-readers](twospills-readers/scenario.json), [twospills-far](twospills-far/scenario.json) | Which of two arrays gets a cell that both want, with other histories and places. |
| [trialmeet-clear](trialmeet-clear/scenario.json) | Cells in an array's way are cleared and filled again, and a value takes the place of the array's formula. |
| [trialmeet-computed-automatic](trialmeet-computed-automatic/scenario.json), [trialmeet-computed-manual](trialmeet-computed-manual/scenario.json) | A formula that finds a table's cell through INDIRECT, only after another input changed, has the table's new value. |
| [trialmeet-faces](trialmeet-faces/scenario.json) | A LAMBDA value shows as `#CALC!` in a table's cell too, and an array in one cell shows its first value. |
| [trialmeet-precision](trialmeet-precision/scenario.json) | Under precision as displayed 2.34 entered in a cell with the format `0.0` is 2.3. The table's own value 1.27 for that cell stays 1.27. |
| [trialmeet-waiting](trialmeet-waiting/scenario.json) | Under manual calculation Range.Calculate on the table leaves it as it is. The next calculation gives each trial the new values, also of a formula that only one trial reads. |
| [sortrefs-mixed](sortrefs-mixed/scenario.json) | Ranges with a fixed end, whole rows, several columns and ends in the other order are shortened by a sort past the edge. The same formulas copied there are `#REF!`. |
| [wholelines-entered](wholelines-entered/scenario.json), [wholelines-opened](wholelines-opened/scenario.json) | The same formulas over every row or column, entered and read from a file, are filled down. Where a relative end moves, the entered ones give `#REF!` and those from the file do not. A range over the whole sheet gives `#REF!` in both. |
| [wholelines-copied](wholelines-copied/scenario.json) | A copy to another column works and one to another row gives `#REF!`. Inserted or deleted rows leave `=ROWS(A1:A1048576)` at 1,048,576. |
| [showspill-general](showspill-general/scenario.json) | Under precision as displayed a new format of a spill's first cell calculates the spill, the one it has already does not, and one of its other cells waits. Four more workbooks of that round hold RAND and are tests of calc-host instead. |
| [entrytable-over](entrytable-over/scenario.json), [entrytable-over-wide](entrytable-over-wide/scenario.json) | Numbers, texts and formulas written over what stands right under or beside a table. |
| [entrytable-formulas](entrytable-formulas/scenario.json), [entrytable-right](entrytable-right/scenario.json), [entrytable-parts](entrytable-parts/scenario.json) | Formulas entered under a table make a total row, to its right a column. Then the total is cleared, replaced and written under. |
| [manualentry-pending](manualentry-pending/scenario.json), [manualentry-readers](manualentry-readers/scenario.json) | Entries into spills that wait for another size under manual calculation, and what their readers show. |
| [nametext-kinds-opened](nametext-kinds-opened/scenario.json), [nametext-kinds-entered](nametext-kinds-entered/scenario.json) | `=@Name` for 16 kinds of names, from a file and entered: the text keeps its `@` for all. |
| [nametext-narrowed](nametext-narrowed/scenario.json), [nametext-plain-widened](nametext-plain-widened/scenario.json) | A name goes from a range to one cell, a constant and two areas, and the other way. Each formula keeps the text it was entered with, and one without `@` calculates as if it had one. |
| [nametext-indirect](nametext-indirect/scenario.json) | SUM, ISREF and ROWS of INDIRECT for the same 16 names: only the two that write one cell or one range are references. |
