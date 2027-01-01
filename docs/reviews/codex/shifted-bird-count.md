# Inserting a cell erases a count below a shortened formula

**Insert → Shift cells down loses a typed 29 and saves a total of 11 instead of 40.** Create Table can do the same to cells below the table, even across a blank row. Undo restores the entry. Redo loses it again. Saving and reopening **before** the shift prevented the loss in these cases. Reopening afterwards did not recover it.

## The cell that used to hold 20 now belongs to the person who typed 29

1. In a blank sheet with Automatic calculation, enter 2 in D1, `=SEQUENCE(D1,1,11,9)` in A1 and `=SUM(A1:A2)` in D2. The formula in A1 fills A1:A2 with 11 and 20. Save as XLSX and reopen.
2. Change D1 to 1. A2 is now empty. Type 29 there. D2 gives 40.
3. Select A1 and choose Insert → Shift cells down. A2 now has 11. **A3 is blank.** D2 correctly changes its reference to `=SUM(A2:A3)` but gives 11. The saved worksheet has no 29.

Inserting the cell should move both entries down by one. With `=13+16` in place of the typed 29, A3 has 29 and D2 gives 40. Starting from a file that held only one result also keeps 29. Neither control changes the counts or the sum before Insert.

An even smaller example needs no change of length. Enter `=SEQUENCE(2,1,11,9)` in A1, save and reopen, then type 29 in A2. A1 shows `#SPILL!` because the 29 is in its way. Insert a cell at A1, shifting down. **The formula fills A2:A3 with 11 and 20.** The 29 is gone. Without reopening first, the shifted formula remains blocked and A3 keeps 29.

## A table in A1:A3 can erase A6

Put 13 and 17 in A1:A2 and leave A3 empty. Repeat steps 1 and 2 with the sequence in A4, the new 29 in A5 and `=SUM(A4:A5)` in D2. Select **A1:A2 explicitly**, create a table named Birds and clear “My table has headers”. The new heading and both inputs are correct. The unrelated 11 moves to A5, but **the 29 never reaches A6**. The file has `SUM(A5:A6)` with result 11. No region guessing, filtering or clipboard operation is involved.

## The shift writes the old result area over the new entry

[Insert and Delete](../../../apps/dna-kit/src/dialogs/insert_delete.rs#L126-L132) send the selected rectangle and direction. [Shifting individual cells](../../../crates/calc-skin-host/src/batch.rs#L2624-L2661) and [making space for a table heading](../../../crates/calc-skin-host/src/batch.rs#L1991-L2015) both use `ShiftCells`.

The shift [moves numbers and text first](../../../crates/calc-host/src/shift.rs#L232-L255), then [writes the formula over its old area moved by one](../../../crates/calc-host/src/shift.rs#L291-L328). In the first example it puts 29 in A3, then writes the array over A2:A3. [The document clears that rectangle](../../../crates/calc-doc-model/src/root.rs#L1162-L1178) and enters the formula in A2. Only 11 comes back. An ordinary formula below it gets written later, which explains why `=13+16` survives.

[The earlier repair](https://github.com/DnaCalc/DnaCalc/commit/10775aef992a70ae14918c32c7ccac4a972a1df9) protects new entries when [the formula stays in place](../../../crates/calc-doc-model/src/root.rs#L817-L828). Its [example](../../../tools/workbook-cases/cases/cells-inserted-beside-an-opened-spill-entered-into.json) shifts the next column. Here the formula itself moves. A fixed array has a declared range. The last saved size of a dynamic result does not give the formula ownership of later entries there.

## The same old range can prevent Create Table

Repeat steps 1 and 2 with `=SUM(A1:A3)` in D2 and add 38 in A3. The three counts total 78. Try Create Table with “My table has headers” cleared and either explicit selection on a fresh copy:

| Selected | Immediately | After saving and reopening again |
|---|---|---|
| A1:A2 | “Table data cannot contain array formulas” | A1:A3, total 78 |
| A2:A3 | Refuses to shift cells | A2:A4, total 78 |

The first selection [moves the old two-cell definition into the table](../../../crates/calc-host/src/tables.rs#L3333-L3338). The second contains only typed numbers, but the [check for splitting an array](../../../crates/calc-host/src/shift.rs#L104-L140) still sees A1:A2. In 192 trials, 32 refused and left the file unchanged. All 32 had a successful counterpart with a **byte-identical** XLSX immediately before the command. A full rebuild did not help. The 160 accepted trials preserved the sums and counts through Undo, Redo, rebuild and reopening. I checked 352 files. These refusals are part of the same finding.

## Run the cases

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh shifted_bird_count target/shift-review
bash docs/reviews/codex/cases/entry.sh table_after_shrink target/shift-review
```

On clean isolated Linux x86-64 builds of master `976334e0fc149b67ce02efd9ee06454a229db1ae` and `76681e5c6ff8c066c4e1719b2122b48beea720fb`, the [shift case](cases/entry.rs#L3436-L3488) lost 29 both ways and passed all six controls. The [table case](cases/entry.rs#L3490-L3523) accepted only the two reopened selections. Both failed at the final comparison. The larger trials used `976334e0f`. I used Classic's workbook commands, without a browser or live Excel.

In 216 further trials I shortened rows and columns from two or four results, then entered 97, `=90+7` or Owl in the first free cell. I inserted or deleted a blank before the formula, or created a table above it with or without a new heading. **20 numbers and 20 labels disappeared**, eight losses per shifting command. No formula was lost. All 72 trials without an initial reopen and all 72 reopened again after the new entry preserved it. A count of 43 beyond the original result survived every move. Undo restored all entries. Redo, full calculation, rebuild and reopening repeated each outcome. I checked the ranges, 1,454 other cells and 432 SUM and COUNTA results in the 216 files. Only the worksheet differed from the reopened control for the 20 missing numbers. For the 20 missing labels the shared strings differed too.
