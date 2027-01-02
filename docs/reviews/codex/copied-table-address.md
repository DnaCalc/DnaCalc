# Deleting a sheet copy changes 47 to zero on the original

**Copy a sheet and delete only the copy.** The original still has 47 in K3, but a formula that read K3 now reads `#REF!`. With IFERROR the change looks like a zero count. Neither recalculating nor reopening restores the reference.

## Two commands break the original

1. In a new workbook put `Count` in A1, 11 in A2 and 47 in K3. Make A1:A2 a table with headers called `K`. Enter `=IFERROR(K3,0)` in G1. It gives 47. For comparison, put `=IFERROR($K$3,0)` in G2.
2. Copy the sheet to the end of this workbook. DNA Calc gives the new table the name `K3`. Both original results still say 47.
3. Delete the new sheet. Confirm the deletion. Look at the original sheet.

| Action | Original G1 | Original G2 | Original K3 |
|---|---:|---:|---:|
| Copy Sheet | 47 | 47 | 47 |
| Delete the copy | **0** | 47 | 47 |
| Undo | 47 | 47 | 47 |
| Redo | **0** | 47 | 47 |
| Change K3, calculate in full, save and reopen | **0** | 53 | 53 |

The saved G1 contains `IFERROR(#REF!,0)`. Just `=K3` in G1 with no G2 also suffices: it changes to `=#REF!`. The formula referred to a cell on its own sheet before the copy existed. Nothing removed that cell.

**Giving the original table the name `K_` before copying prevented the loss.** Its copy was `K_3`. The fixed reference also kept working throughout these trials. Renaming the copy afterward is itself a trigger.

## A rename redirects the count instead

Start again. This time copy A1:A2 and paste the whole table at D1. Rename the pasted table to `Robins`. Original G1 now says `=IFERROR(Robins,0)` and gives **11**. Change D2 to 29 and K3 to 53. G1 reopens at **29**. G2 gives 53. Converting the pasted table to a range instead of renaming it changes `K3` to `Sheet1!$D$2`. Renaming or converting the table on a copied sheet also redirects the original formula to that copy.

There is a third way to see the conflict. Enter `=K3` in G1 **before** Copy Sheet and in G2 on the original **after** it, leaving both sheets in place. Change the copied A2 to 29 and the original K3 to 53. Both original cells display `=K3` in the Formula Bar. G1 gives 53 and G2 gives 29. The file holds `K3` and `K3[]` respectively. The same split occurred with `SUM(K3)` and `IFERROR(K3,0)`. With `K_` all three pairs gave 53 twice.

## The copy gets a name that ordinary table creation avoids

[Microsoft's naming rule](https://support.microsoft.com/en-us/office/using-structured-references-with-excel-tables-f5ed2452-2337-4f71-bed3-c8ae6d2b276e) says a table name cannot be a cell reference. [Normal creation](../../../crates/calc-host/src/tables.rs#L1398-L1405) and [renaming](../../../crates/calc-host/src/tables.rs#L2084-L2093) derive a [display name](../../../crates/calc-doc-model/src/table_names.rs#L127-L152) that avoids addresses. [Excel set 33](excel-questions/copied-table-address.md) gives `K_3` for `K` and `K__3` for `K_`. The [updated copy rule](../../../crates/calc-host/src/tables.rs#L1264-L1276) follows that spelling.

Before the repair, [Copy Sheet](../../../crates/calc-host/src/sheet_copy.rs#L546-L559) and [whole-table paste](../../../crates/calc-host/src/tables.rs#L1320-L1330) instead appended a free number. With one new table, the next ID was 2 and the first suffix was 3. The check excluded taken names but let `K3` through as both `name` and `displayName`.

- [Delete Sheet](../../../apps/dna-kit/src/dialogs/sheet_tabs.rs#L238-L246) removes the [deleted sheet's table references](../../../crates/calc-engine/src/structural.rs#L125-L138). [The rewrite](../../../crates/calc-fml/src/reference/structured.rs#L260-L267) matches the bare `K3` and replaces it with `#REF!`.
- [Rename](../../../crates/calc-fml/src/reference/structured.rs#L248-L258) and [Convert to Range](../../../crates/calc-fml/src/reference/structured.rs#L300-L317) also match the bare word when [rewriting formulas across sheets](../../../crates/calc-host/src/tables.rs#L943-L975).
- Fresh [entry](../../../crates/calc-host/src/shown.rs#L186-L197) recognizes the new table and [adds brackets](../../../crates/calc-fml/src/reference/structured.rs#L228-L245). The [Formula Bar hides them](../../../crates/calc-fml/src/reference/structured.rs#L195-L204).

In four scratch copies I changed **only** the second table's `displayName` from `K3` to `K3_`. I left its `name`, the worksheets and all other parts unchanged. All ten trials with the new display name kept 53. The same ten trials with the original files gave 0 or 29. A repair needs to distinguish cell references from explicit table references in existing files as well as avoid creating new conflicts.

This differs from [a table becoming a local name](table-scope.md) and [a copied formula reading the old table](copied-bird-count.md). This formula never used a table, LET, LAMBDA or a sheet qualifier.

## The worksheet lost the reference before I wrote the model

The native Copy Sheet and Delete Sheet trial gave zero instead of 47. The [TLA+ model](cases/CopyAddress.tla) then reproduced the loss and generated more orders to test. In the shortest trace both counts start at 11. TLC reports `Invariant FollowsCell is violated`.

| State | Copied table | G1 reads | G1 | Expected |
|---|---|---|---:|---:|
| Initial | None | Cell K3 | 11 | 11 |
| `C` Copy Sheet | K3 | Cell K3 | 11 | 11 |
| `D` Delete Sheet | None | Lost reference | **0** | 11 |

I replayed all orders of copying, changing original K3 to 53 and saving and reopening, with one of three commands on the copy. Rename and Convert also included changing the copied count to 29, before or after the command. I varied the initial K3 between 11 and 47 and the original table between `K` and `K_`. Each edit included Undo and Redo. Each trial ended with full calculation and another reopening.

| Command | Histories | Wrong at end | Looked right at the command |
|---|---:|---:|---:|
| Delete the copied sheet | 48 | 24 | 0 of 24 |
| Rename the copied table | 320 | 160 | 20 of 160 |
| Convert it to a range | 320 | 160 | 20 of 160 |

All 344 `K` trials lost the reference. All 344 `K_` controls kept it. On each of two builds, all 21,728 calculated readings matched the predictions. I followed worksheet relationships and checked 6,320 attached tables, 11,120 inputs and 8,160 formulas and results across 4,080 saves per build. Of 760 changed references, 712 already gave a wrong number. All 4,080 file pairs agreed part for part. TLC checked completion in 1,932 states. Avoiding `K3` in the model preserved the reference, value and completion in 1,932 states. This checks the model, not a product repair.

On the newer build I also copied the original three times. With 11, 29 and 47 in K3:K5, deleting the copies in sequence took the original sum of the three IFERROR calls from **87 to 76 to 47 to 0**. Lean checked that each subset has a distinct sum. I tried all six deletion orders with and without reopening before deletion. `K`, `May`, `Oct`, `XFC` and `XFD` lost the corresponding references in all 60 trials. `K_`, `XFE` and `Birds` kept 87 in all 36 controls. All 96 fixed-reference sums kept 87. The saved files contained all 288 original counts and 180 substitutions of `#REF!`.

## Run the case

From the repository root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/entry.sh copied_table_address target/copied-table-address
```

The [native case](cases/entry.rs#L4500-L4556) failed only its final comparison on clean isolated master `a419f79f49a46d41a316e71bcd203109292ccb8e` and `36a1c43a8cdd5e2bf4eccff61fd074e7bc448a16`. The two controls gave 47, 47, 53. Delete gave 0, 0, 0 and rename gave 11, 29, 29. Native Linux workbook commands, no browser or live Excel.

With TLC 2.19 the first run reports the counterexample. Run the remaining commands to check completion separately and then both invariants with a distinct display name.

```sh
mkdir -p target/copied-table-model
cp docs/reviews/codex/cases/CopyAddress.{cfg,tla} target/copied-table-model/
cd target/copied-table-model
tlc -workers 1 CopyAddress
sed '/^INVARIANT/d' CopyAddress.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths CopyAddress
sed 's/AvoidAddress = FALSE/AvoidAddress = TRUE/; /INVARIANT/a INVARIANT KeepsReference' CopyAddress.cfg > Keep.cfg
tlc -workers 1 -config Keep.cfg CopyAddress
```
