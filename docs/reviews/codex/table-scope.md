# Renaming a table changes a total from 40 to 22

**Rename the table without touching either formula.** Both cells still show the same formula, but one has stopped counting the birds in the table. Undo restores 40. Typing the original table name again does not. After an edit, the wrong result survives a full calculation and reopening.

## The local 11 replaces the table

1. Enter `Count`, `7` and `22` in C1:C3. Make a table with headers called `Birds`.
2. In E1 enter `=LET(Finch,11,Birds,SUM(Birds),Birds+Finch)`. In E2 enter `=LET(Finch,11,Birds,SUM(Birds[]),Birds+Finch)`.
3. On Table Design change the table name to `Finch`. Leave both formulas alone.

| Action | E1, entered with `Birds` | E2, entered with `Birds[]` |
|---|---:|---:|
| Start | 40 | 40 |
| Rename to Finch | **22** | 40 |
| Undo | 40 | 40 |
| Redo | **22** | 40 |
| Change C2 to 15, calculate in full, save and reopen | **22** | 48 |
| Rename back to Birds and reopen again | **22** | 48 |

The sum supplies the value for the local name `Birds`. At that point the name being assigned cannot yet stand for its own value. Both sums initially read 7 + 22. After the rename the Formula Bar shows `SUM(Finch)` in both cells. The file distinguishes them: E1 contains `SUM(_xlpm.Finch)`, which reads the local 11, while E2 contains `SUM(Finch[])`, which reads the table. E1 now adds 11 twice. Renaming back leaves `SUM(_xlpm.Finch)` in E1.

One count and one formula suffice. With just 29 under `Count`, `=LET(Finch,11,Birds,SUM(Birds),Birds)` went from 29 to 11 on rename. After changing the count to 15 and restoring the table name it reopened at 11.

For this one-column table, **`SUM(Birds[Count])` kept working** and made the reference visible. Changing the local `Birds` to `Counted` or `Finch` to `Sparrow` also kept the total right.

[Microsoft's rule for a table rename](https://support.microsoft.com/en-us/office/using-structured-references-with-excel-tables-f5ed2452-2337-4f71-bed3-c8ae6d2b276e) says Excel updates the structured references throughout the workbook. The [previous Excel recording](../../../crates/calc-host/tests/fixtures/engine/tableparam-enter/scenario.json#L32-L71) covers entering a displayed formula again. That can turn a table into a parameter in Excel too. **Here the rename alone changed the value.** [Excel set 33](excel-questions/table-scope.md) and the repaired DNA Calc preserve the result on rename.

## Copy Sheet chooses the conflicting name itself

Start again with `Birds` and replace `Finch` with `Birds3` in the two original formulas. Copy Sheet within the workbook. DNA Calc [chooses `Birds3`](../../../crates/calc-host/src/tables.rs#L1265-L1269) for the new table and [rewrites the copy's formulas](../../../crates/calc-host/src/sheet_copy.rs#L546-L579). The source stays at 40 twice. The copy gives **22 and 40** before any other edit. Changing C2 to 15 in the copy leaves **22 and 48** on reopening.

I copied before and after the original, with and without reopening first, with C3 at 4 or 22. All eight copies with a local `Birds3` lost the reference. In four the totals agreed until the edit. All eight with a local `Birds4` worked. The 16 files had the right tables and inputs. Only the eight wrong formulas stored `SUM(_xlpm.Birds3)`.

## Entry loses the distinction before the rename

On [entry](../../../crates/calc-host/src/session.rs#L4071-L4086), the host [stores table references](../../../crates/calc-host/src/shown.rs#L186-L197) before marking local names. It normally [adds `[]` to a bare table name](../../../crates/calc-fml/src/reference/structured.rs#L228-L245). But [the rewrite](../../../crates/calc-fml/src/reference/structured.rs#L377-L420) collects every parameter in the entire formula and skips matching words everywhere. It skips the table inside `SUM(Birds)` even though the local `Birds` only comes into scope [after that sum](../../../crates/calc-fml/src/array_form.rs#L1266-L1284). The first saved file therefore has `SUM(Birds)` beside `SUM(Birds[])`.

[Table Design](../../../apps/dna-skin-runtime/src/edits/tables.rs#L25-L31) sends the [rename](../../../crates/calc-skin-host/src/tables.rs#L30-L39) through [the host](../../../crates/calc-host/src/tables.rs#L2067-L2100). The [replacement](../../../crates/calc-fml/src/reference/structured.rs#L251-L259) keeps whatever brackets were there. Plain `Finch` now means the local 11. The [display code](../../../crates/calc-fml/src/reference/structured.rs#L195-L204) hides the brackets on the other reference. The existing [rename test](../../../crates/calc-fml/src/reference/structured.rs#L923-L940) passes. It covers a local use and a table separately.

In each of two scratch copies I exchanged just the brackets on three pairs of sums before the rename. All six failures moved to the formerly correct cells. All 24 other formulas in those columns followed the inputs after editing and reopening. Preserving the table where the old local name is **out of scope** would keep the distinction on entry. A rename also needs to handle existing files with bare references.

## TLC found a one-command failure

The [model](cases/TableScope.tla) asks whether the result stays equal to C2 + C3 + 11. It models which value the reference denotes. It does not parse formulas or execute the application.

| State | Table name | SUM reads | Actual | Expected |
|---|---|---|---:|---:|
| Start | Birds | 7 and 22 | 40 | 40 |
| `F` | Finch | Local 11 | **22** | 40 |

`W` renames to Wren, `B` restores Birds after a rename, `E` changes C2 to 15 and `P` saves and reopens. Each happens once, in all 80 legal orders. With C3 set to 4 instead of 22 the original total is already 22. Then a rename before the edit looks harmless until the total should rise to 30. TLC checked completion in 2,628 states. Using scope to preserve the table in the model also passed value agreement in 2,628 states.

I replayed the 160 histories in DNA Calc with Undo and Redo after every change, a final full calculation and another reopening. Each workbook had six variants of each of three formulas: the single LET above, two separate LET calls and two separate LAMBDA calls. In the latter two, the unrelated local `Birds` in the second call affected the first. The nineteenth cell used `Birds[Count]`.

On both `468eeaaf3` and `9babccb71`, all 46,080 readings matched the model and all 2,560 column controls followed the inputs. **480 of 2,880 final formula results were wrong.** In 135 of those the error was invisible on the rename. The 960 files per build held 1,920 input counts and 18,240 formulas and results, including 1,332 wrong values across intermediate and final saves. All table names and ranges agreed with the actions. The files matched part for part across builds.

## Run the cases

From the repository root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/entry.sh table_scope target/table-scope-review
bash docs/reviews/codex/cases/entry.sh copied_table_scope target/table-scope-review
```

Both [native workbook cases](cases/entry.rs#L4433-L4498) failed only their final comparison on clean isolated master `36a1c43a8cdd5e2bf4eccff61fd074e7bc448a16` and on the earlier builds `9babccb71363ee11f8bfbea1aae63b458e7a54b8` and `468eeaaf3d6a228e609e60fd42408d49418fc0f4`. The 16 additional sheet copies ran on `9babccb71`. Native Linux, no browser or live Excel.

With TLC 2.19 the first run reports `Invariant TracksTable is violated`. The next run checks completion and the last checks both properties with scope preserved.

```sh
mkdir -p target/table-scope-model
cp docs/reviews/codex/cases/TableScope.{cfg,tla} target/table-scope-model/
cd target/table-scope-model
tlc -workers 1 TableScope
sed '/^INVARIANT/d' TableScope.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths TableScope
sed 's/Scoped = FALSE/Scoped = TRUE/' TableScope.cfg > Keep.cfg
tlc -workers 1 -config Keep.cfg TableScope
```
