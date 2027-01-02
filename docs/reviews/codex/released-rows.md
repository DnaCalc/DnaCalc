# A second Save can lose a typed number or leave the workbook unable to open

**After a formula stops filling B3, enter 97 there and save. The file opens correctly. Change only A2 and save during calculation. DNA Calc now reads B3 as empty.** If B3 contains `=97` instead, DNA Calc refuses to open the workbook. The open window shows the correct total and says there are no unsaved changes.

If the original window is still open, **finish calculation and save again before closing**. If you have already reopened a copy with the wrong total, keep the original file. In eight tests, saving after a further, unrelated edit removed the entered cell itself from the worksheet XML.

## Reproduce with one count and two saves

1. In Automatic enter 4 in A1, 11 in A2, `=SEQUENCE(A1,1,A2,18)` in B1 and `=SUM(B1:B4)` in C1. B1 fills four rows with 11, 29, 47 and 65. C1 gives 152. In D1 through D63 enter `=A2+1`, `=A2+2` and so on through `=A2+63`. These formulas keep calculation busy. Save as Birds.xlsx and reopen.
2. Change A1 to 2. Wait for C1 to show 40 and B3:B4 to clear. Enter 97 in B3. C1 gives 137. Save and keep the window open. An independent copy of this save opens with 137.
3. Change only A2 to 13. Save to the same file before calculation finishes. The [case](cases/entry.rs#L4905-L4971) puts Save between the first two calculation turns without racing the clock. Compare with saving again after completion. Repeat with `=97` in step 2.

| What was entered in B3 | After the first Save | After the second Save | After saving again when done |
|---|---:|---|---:|
| `97` | 137 | **44**, B3 empty | 141 |
| `=97` | 137 | **Open refused** at B3 | 141 |

These are reopened results after a full rebuild. A2 sets only the first number. A1 still says two rows. The new counts are 13 and 31, so 13 + 31 + 97 = 141. The last edit neither touches B3 nor extends the formula into it. Undo and Redo in the original window give 137 and 141.

## One character in the file decides whether B3 survives

All three files still contain the 97. The first and last describe B1 as filling `B1:B2`. The middle one has no result for B1 but says it fills **`B1:B4`**, the range when the workbook opened. Changing only that `4` to `2` in `xl/worksheets/sheet1.xml` restored 141 in all 80 affected files. Reversing the change in 16 good files caused eight lost numbers and eight refusals.

- Desktop [Save](../../../apps/dna-calc-desktop/src/app/files.rs#L216-L226) uses [the same host command](../../../crates/calc-skin-host/src/file.rs#L81-L104) as the test. It marks the workbook saved after a successful write.
- With a pending result in Automatic, [the host omits the value](../../../crates/calc-host/src/save.rs#L524-L542) before adding the current spill range. [The writer](../../../crates/calc-doc/src/save/sheet.rs#L1687-L1703) changes the existing `ref` only if it receives a range.
- [The reader](../../../crates/calc-doc/src/load/sheet.rs#L635-L692) treats a number within that range as a cached result, not an input. It rejects another formula there. Eight normal window opens gave 44 and eight returned the formula refusal, even without the test's forced rebuild.

This differs from [old totals left in a file](saving-birds.md). Here recalculation cannot recover the missing input. The [earlier shrink test](../../../crates/calc-host/tests/round_trip.rs#L36524-L36545) saves after calculation and does not enter a new value in the released cells. Check horizontal spills, changes of sheet layout and other save formats separately.

In Automatic, [Windows Excel set 37](../codex-answers.md#L148) finished calculation before saving. DNA Calc can save earlier. The repaired case passed on `10abf90b0`. Whether [Excel can recover B3 from an affected file](excel-questions/saving-birds.md#can-excel-recover-an-entry-below-a-shortened-spill) remains open.

## What the model predicted

An independent `FILTER` test passed. Inspecting its intermediate files revealed an old range without results. A worksheet test then exposed the lost entry. **Before testing a second Save, [TLC](cases/ReleasedRows.tla) predicted that the first successful Save would not protect B3 unless the user reopened that file.** Its trace starts just after entering 97: save a two-row range, change A2, save a four-row range. TLC chose B3 and 63 other readers. The native test reproduced that sequence. Reopening between saves prevented both failures.

I tested 432 histories per build: `SEQUENCE` or `=FILTER(SEQUENCE(4,1,A2,18),SEQUENCE(4)<=A1)`, 62, 63, 126 or 127 readers, one to three turns, B3, B4 or B5, number or formula, and no prior Save, prior Save or prior Save with reopen. I extended the sum through B5 to include the control outside the opening range. Of 180 saves with work pending, 40 lost a number, 40 prevented opening and 100 preserved the input. Half the failures followed a good Save. All 252 completed saves worked. The 1,152 pairs of files, including the controls, matched part for part across builds.

The first model got the timing wrong in 36 `FILTER` trials. [A turn allows 64 units](../../../crates/calc-skin-host/src/lib.rs#L3228), and [one formula can take several](../../../crates/calc-engine/src/recalc.rs#L345-L361). Counting single-unit steps at 16 reader counts per formula showed two extra units for the `SEQUENCE` sheet and four for the `FILTER` sheet. With those measurements the model predicted all 96 new trials at 188 through 191 readers, saving after three or four turns. Eight lost the number and eight failed to open. The other 80 gave 141.

## A correct sum can hide 126 missing visits

[Lean](cases/ReleasedRows.lean) proves that dropping zero observations preserves a sum but raises the exact mean when the remaining total is positive. I tried 4, 8, 16, 32, 64 and 128 visits. After shrinking to two rows, I entered zeroes in all the rows the formula released. I saved while calculation was pending or after cancelling it. With 128 visits the total stayed 44 but the count fell to two and the average rose from 0.34375 to 22. All 24 such trials lost the zeroes. All 24 controls with the zeroes below the original range kept them. Finishing calculation and saving again from the original window worked in every trial.

## Run the case

Native Linux workbook commands, no browser, physical keystrokes or live Excel. The short case failed only its final comparison on clean isolated [8b96da2b2](https://github.com/DnaCalc/DnaCalc/commit/8b96da2b2efd2419010211e0041321c3b2ecec32) and [0ed078a29](https://github.com/DnaCalc/DnaCalc/commit/0ed078a29fc2a4199319a66cc44d5dbf0733a7f8). The fresh timing and zero-count trials ran on 8b96da2b2.

```sh
cases=docs/reviews/codex/cases
RUST_MIN_STACK=16777216 bash "$cases/entry.sh" released_rows target/released-rows
lean "$cases/ReleasedRows.lean"
mkdir -p target/released-model
cp "$cases"/ReleasedRows.{tla,cfg} target/released-model/
(cd target/released-model && tlc -workers 1 ReleasedRows.tla)
```

TLC reports `SafeAgain` violated. In the copied configuration set `OtherWork = 4` for the `FILTER` sheet. Set `Protect = TRUE` and add `Opens KeepsInput` to the invariants to model writing only the anchor while no result stands. All five invariants and completion passed in 1,296 states for each setting. That checks one alternative in the model. It does not establish the right file format for Excel or repair DNA Calc.
