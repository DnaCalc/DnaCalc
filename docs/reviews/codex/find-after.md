# Searching by column for the next blank after B4 goes back to A1

**Open · 2026-12-29 · DNA Calc**

A macro looking for the next free slot in A1:C4 gets the wrong column. An entry outside that range changes which blank the macro gets, even though the two cells immediately beside the starting point in search order are always empty.

## Reproduce

Enter `head` in D2 of an otherwise blank sheet. Run the [two searches](cases/find-after.txt) with `After` set to B4:

```vb
Set slot = Range("A1:C4").Find("", Range("B4"), xlFormulas, xlWhole, xlByColumns, xlNext)
```

Read `slot.Address`, then repeat with `xlPrevious`. In another fresh workbook add `note` in D3 before searching.

| Contents outside A1:C4 | Next | Previous |
|---|---|---|
| D2 only | A1 | C3 |
| D2 and D3 | C1 | B3 |
| Expected in both | C1 | B3 |

Microsoft specifies that [Range.Find](https://learn.microsoft.com/en-us/office/vba/api/excel.range.find) begins after the given cell and wraps at the end of the range. [xlByColumns](https://learn.microsoft.com/en-us/office/vba/api/excel.xlsearchorder) searches down one column before moving to the next. B4 is the bottom of the middle column. Its immediate successor is C1 and its predecessor is B3. Neither search needs to wrap. The [recording](../../../crates/calc-host-vba/tests/fixtures/real-macros-9/excel.tsv) covers empty cells through the row below used data and a start at the bottom of a single column (questions 9–14). Both expected matches are within that limit even without the note. No recording of this exact combination or live Excel run.

From DnaCalc, with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh find-after
```

On the isolated clean build of master `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, the [ordinary macro driver](cases/macros.sh) passed the control then failed the D2-only case with both interpreter and JIT requests (en-US, automatic). In a separate search of A1:C6 with E4 occupied, 64 of 1,152 addresses differed from walking the rectangle and skipping ineligible cells. Every difference had column order and started in A6 or B6. The cases included merged cells, a spill, formulas returning empty text and searches of values or formulas.

## Where the column is lost

`crates/calc-host/src/automation/find.rs:265–282` accepts B4 inside the requested range. Lines 384–399 shorten the rectangle to A1:C3 with only D2 occupied. When the start is below the new bottom, they substitute the last cell for a forward search and the first for a backward search. `first_gap` then wraps, losing which column the macro supplied. Check FindNext and FindPrevious, which use the same path, and ranges with more than one area.

Found while reviewing `cd4ef02c5` and `f6dfb2852`. The existing ranges and real-macro tests passed. I found no matching report in the tracker or earlier reviews, including dc-oxh8w.15 and dc-3zb90.
