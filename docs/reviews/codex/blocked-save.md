# Saving over a spill result can lose the edit or prevent reopening

**Type 97 where a formula currently shows 13. If you save while DNA Calc is still calculating, the open sheet finishes at 97 and reports no unsaved changes. Reopen the file and the 13 is back. Enter `=97` instead and DNA Calc refuses to open the file.** One edit and one Save suffice.

If the original window is open, **let calculation finish and save again before closing**. After cancelling, run a full calculation first. Keep a copy of the original file if you have already reopened it. Saving from the reopened window can replace the 97 in the file with 13.

## One edit replaces a result with an input

1. In Automatic, enter `=SEQUENCE(3,1,11)` in B1. It fills B1:B3 with 11, 12 and 13. Put `=IFERROR(SUM(B1#),B3)` in F1. It gives 36. Put `=B3+1` through `=B3+63` in G1:G63 to keep the calculation busy. Save as Birds.xlsx and reopen.
2. Type `97` in B3. Save before calculation finishes. The [Classic case](cases/entry.rs#L5065-L5127) places Save between two calculation turns, using the normal [64-unit budget](../../../crates/calc-skin-host/src/lib.rs#L3232). No timer is involved.
3. Compare opening that copy with opening a copy saved after calculation. Repeat with `=97` in B3.

| B3 entry | F1 in the original window | Open the early save | Open the completed save |
|---|---:|---|---:|
| `97` | 97 | **36**. B1 fills B3 again | 97 |
| `=97` | 97 | **Open refused** at B3: “a formula inside the area an array formula or data table fills” | 97 |

DNA Calc accepts the edit. B3 now has an input, so B1 must show `#SPILL!` and F1 must return B3. Undo gives 36 and Redo gives 97. A full rebuild of the early file cannot restore a missing input. The short case opens both copies through a normal window without requesting a rebuild.

This is separate from [the repaired second Save](released-rows.md). There the formula had already stopped filling B3 before the edit. The [repair test](../../../crates/calc-skin-host/tests/reviewed_results.rs#L2987-L3053) enters 97 below a shortened spill. Its original review case still passes. Here the **entry itself stops the spill**. It can fail on the first Save of a new workbook, too.

## The file gives B3 two owners

The early file contains the new B3 input and no current B1 result. Yet `xl/worksheets/sheet1.xml` still says B1 fills `ref="B1:B3"`. The completed save says `ref="B1"`. The number is still in the early file. It disappears as an input when the reader interprets that range.

1. The [authored model](../../../crates/calc-doc-model/src/root.rs#L768-L775) excludes a cell with its own entry from a dynamic array. The [engine](../../../crates/calc-engine/src/state.rs#L1643-L1647) still has the last published range until calculation replaces it.
2. [Save](../../../crates/calc-host/src/save.rs#L534-L546) leaves out the stale result but asks [which cells the formula fills](../../../crates/calc-host/src/save.rs#L453-L462). That code chooses the published range when present. The [writer](../../../crates/calc-doc/src/save/sheet.rs#L1687-L1703) uses it. [Desktop Save](../../../apps/dna-calc-desktop/src/app/files.rs#L216-L226) calls the same [host command](../../../crates/calc-skin-host/src/file.rs#L81-L104) as the case.
3. The [reader](../../../crates/calc-doc/src/load/sheet.rs#L635-L692) treats a number inside that range as a cached result. A separate formula there stops the open.

On `294383206`, changing **only** the range to `B1` restored every one of 112 affected files. Putting the old range into 32 completed files lost 16 numbers and made 16 files unreadable. In 48 ordinary reopens with numbers, the model had no input at the edited cell. After an unrelated edit to H1 and another Save, the file held the spill result in its place. In 36 cases the number changed. In 12 the two numbers were equal. All 48 copies with the shortened range kept the entry.

## The first model never mentioned a file range

I started with a question about calculation: if a spill and an independent formula both give 13 at B3, **which input changes B3 next?** [Obstruction](cases/Obstruction.tla) tries both starting positions and all 360 orders of six actions. Switch twice between a spill result and `=D2`, change the starting count, change D2, edit a reader and save a copy. TLC checks the expected numbers when calculation finishes. It does not read Rust or XLSX. A deliberate mistake that kept the old source when the numbers agreed failed after switching and editing the starting count.

The model passed in 8,550 states. **Replaying its orders against DNA Calc found the failure.** At each Save, opening and rebuilding the copy must give the answers for the edits so far. All live results agreed. Of 2,160 intermediate files on `a9eceaee9`, 240 failed to open: 180 saved during calculation and 60 after cancellation. Those were exactly the files with both `=D2` and a range claiming B3. All 2,160 final files opened.

The [native replay](cases/handoff/obstruction.rs) runs the cancellation variant. On each of `294383206` and `fbb38d980`, it completed 720 trials and failed its last assertion: 120 intermediate copies would not open. The first refusal followed edits to both inputs and the reader, then entering `=D2` and saving before the second switch. The forced full calculations ran 12,240 dependent evaluations on workers with lowered thresholds. I saw no wrong worker result or failure to finish.

I then reduced the failure to the one edit above and tried numbers as well as formulas. In 288 trials per build on `a9eceaee9` and `294383206`, 48 lost a number and 64 refused to open. All 40 pending saves outside the spill and all 136 saves with calculation complete worked. I varied the axis, position, `SEQUENCE` or `FILTER`, 0, 61, 62, 63, 64 or 127 readers and `13`, `=A1` with A1 set to 13, `97` or `=97`. Saving again after completion worked in all 288. Manual with and without calculation before saving kept the entries in 16 separate controls on `a9eceaee9`.

## TLC predicted a failure outside the original file range

After inspecting the files, I modelled the competing ranges in [BlockedSave](cases/BlockedSave.tla). TLC found this counterexample to `NeverCovered` before the larger worksheet trial:

| Step | Original file | Last calculated range | New input | What Save writes |
|---|---|---|---|---|
| Grow to three rows, finish, then type into B3 | B1:B2 | B1:B3 | B3 | Not saved yet |
| Cancel calculation | B1:B2 | B1:B3 | B3 | Not saved yet |
| Save | B1:B2 | B1:B3 | B3 | **B1:B3**, covering the input |

The workbook confirmed it. I used `=SEQUENCE(A1,1,A2)` with A2 set to 11, grew A1 from 2 to 3, waited, entered **36** in B3, cancelled calculation and saved. F1 still gave 36 after reopening. Changing A2 to 29 in the original window left F1 at 36. In the reopened copy it gave **90**.

[Lean](cases/BlockedSave.lean) proves the arithmetic behind this check: increasing the starting count by 18 adds 18 per row to the unblocked sum. A fixed input equal to the old sum hides its own loss until that edit. With 128 rows the reopened result became 11,840 instead of 9,536. This proof concerns integer sums, not the implementation of Save.

All 336 predictions agreed on each build: seven lengths from 3 to 128, new workbook or three opening sizes, last cell or one below, number or formula, pending, cancelled or complete. There were 56 lost numbers, 56 refusals and 224 preserved inputs per build. This model starts after the entry and does not predict how long calculation takes. The two experiments together gave 1,164 matching pairs of workbooks, compared part by part.

## Run the cases

Native Linux, no browser, physical keys or live Excel. The short case failed only its last comparison on clean isolated [a9eceaee9](https://github.com/DnaCalc/DnaCalc/commit/a9eceaee94008696192251c288ce850f63c093aa), [294383206](https://github.com/DnaCalc/DnaCalc/commit/294383206fa7e7d7ce7abac9d08bc88a09b367c2) and [fbb38d980](https://github.com/DnaCalc/DnaCalc/commit/fbb38d980119cacbc6e856b179d112849060a2ba). [Windows Excel set 37](../codex-answers.md#L148) finished calculation before saving in the previous case. [How Excel opens these files](excel-questions/saving-birds.md#can-excel-recover-an-entry-that-blocks-a-spill) is a separate question.

```sh
cases=docs/reviews/codex/cases
out=target/blocked-save
mkdir -p "$out"
cp "$cases"/{Obstruction,BlockedSave}.{tla,cfg} "$out/"
lean -DwarningAsError=true "$cases/BlockedSave.lean"
(cd "$out" && tlc -workers 1 -dump orders Obstruction.tla)
export OBSTRUCTION_DUMP="$PWD/$out/orders.dump" RUST_MIN_STACK=16777216
bash "$cases/entry.sh" blocked_save "$out"
"$out/entry" --exact handoff::obstruction::toggle --nocapture
(cd "$out" && tlc -workers 1 BlockedSave.tla)
```

Run the last three commands separately. On the affected build the first two fail at the final assertions and TLC reports `NeverCovered` violated. To check an alternative, in the copied `BlockedSave.cfg` set `Protect = TRUE` and append `Opens Retains` to the invariants. Writing only the anchor when the range conflicts with the new input passed all five checks and completion in 672 states. That is a model result, not a product repair. Check other file formats separately.
