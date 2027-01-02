# Text to Columns overwrites a spill with Replace off

**Repaired.** [Excel for Windows, set 37](../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37) refuses to write part of an array even with Replace on. [DNA Calc now does too](../../../crates/calc-host/src/split_text.rs#L68-L74). On [10abf90b0](https://github.com/DnaCalc/DnaCalc/commit/10abf90b034915b23d7bcfaa5bf08f82cdead75f) all 144 attempts to write inside a spill stopped without writing either field. The following describes the original fault.

**Splitting `Lake;29` into two cells can remove a 47 from the row below.** The destination still shows 29, but a fixed number now blocks the formula that supplied both counts. Undo restores the results. So does clearing the new number after reopening. To avoid the overwrite, choose an empty destination or skip the count field.

## One split changes a cell outside the destination

1. In A1 enter `Lake;29`. In C1 enter `=SEQUENCE(3,1,11,18)`. This one formula fills C1:C3 with 11, 29 and 47. In E1 enter `=SUM(C2:C3)` and in E2 `=COUNT(C2:C3)`. They give 76 and 2. Neither reads C1.
2. Select A1. Choose **Data > Text to Columns**, delimited by a semicolon. Leave both fields at General. Set the destination to B2 and leave **Replace what is already there** unchecked. Choose Finish.
3. Check C1:C3 and E1:E2. Undo, Redo, save as XLSX and reopen. Repeat from the start with `Lake;76`. For a control, replace the single formula with `=11`, `=29` and `=47` in separate cells before splitting.

| Original counts | Incoming field | B2 | C1 | C2 | C3 | Sum | Count |
|---|---:|---|---|---:|---:|---:|---:|
| Separate formulas | 29 or 76 | Empty | 11 | 29 | 47 | 76 | 2 |
| One spill | 29 | Lake | `#SPILL!` | 29 | Empty | **29** | **1** |
| One spill | 76 | Lake | `#SPILL!` | 76 | Empty | 76 | **1** |

DNA Calc should stop before writing either field. Its [command contract](../../../crates/calc-skin/src/workbook.rs#L2247-L2256) says a cell that would lose what it holds stops the operation unless `replace` is set. A typed number and a separate formula both stop it with “There's already data here.” For a spill the [expected refusal](excel-questions/split-guard.md) is “You can't change part of an array.”

## The check misses results below the formula

The [dialog](../../../apps/dna-kit/src/dialogs/text_to_columns.rs#L131-L141) starts with Replace off and [passes the choice through](../../../apps/dna-kit/src/dialogs/text_to_columns.rs#L175-L181). The [workbook command](../../../crates/calc-skin-host/src/batch.rs#L2267-L2288) asks for the fields before it prepares any writes. [The check](../../../crates/calc-host/src/split_text.rs#L55-L69) asks whether C2 has an input of its own. C2 has a calculated value but only C1 has an input. The host can already [identify the formula supplying C2](../../../crates/calc-host/src/state.rs#L1710-L1720).

After reopening, clearing just B2 and retrying **the same split** now stops at C2. Its new number counts as an input. Clearing C2 restores the original spill and sum. Both checks succeeded in all 72 unrequested overwrites on each build. Directly editing a spill result can block the spill by design. The issue here is the command's explicit overwrite protection.

## What the models found

The first property check asked whether splitting text recovered all selected fields, even when a spill supplied the **source**. It passed. Reading the code suggested checking a spill at the **destination**. A native worksheet first showed `Lake;11` overwriting the 29. I then modeled the distinction between checking stored inputs and checking occupied cells.

**TLC chose the two different ways to miss the damage** before I tried them on the worksheet. With 29, the target looks right but the sum changes. With 76, the sum looks right but an observation disappears. The [model](cases/SplitGuard.tla) fixes the command order: Finish, Undo, Redo, reopen. It varies the height, destination row, incoming number, separate formulas or spill, Replace and Skip. It does not read Rust or model the XLSX writer.

I replayed all 576 settings both immediately and after reopening the starting file on [0ed078a29](https://github.com/DnaCalc/DnaCalc/commit/0ed078a29fc2a4199319a66cc44d5dbf0733a7f8) and [27f4a7b22](https://github.com/DnaCalc/DnaCalc/commit/27f4a7b22a77211ecf66ad66bc4d3cb5fc54a7ee). Per build all 1,152 trials agreed with the input-only check. Of the 72 overwrites with Replace off, 60 changed the sum, ten kept the sum but changed the count, and two kept both while blocking the formula. All 72 corresponding trials with separate formulas stopped. Skipping the second field always preserved C.

## The total can hide 63 missing observations

[Lean](cases/SplitGuard.lean) proves two consequences for nonnegative whole counts, assuming the split leaves only the new number below the formula. The sum can stay unchanged for any length if the new number is the old sum. If the **target and sum** both stay unchanged, every other count must have been zero. Adding a positive count then distinguishes the blocked sheet from the working one.

- I tried lengths 2 through 64 below C1, with 11 in each position. In all 301 trials per build, writing the old total left one fixed number. For 64 counts it was 704. After reopening and adding another row, the result stayed 704 instead of 715.
- I tried one 29 and otherwise zeroes, putting the 29 at every position for lengths 1, 2, 3, 5, 9, 16, 32 and 64. In all 132 trials the destination and total stayed 29, even after the formula should have added a new 47. All 433 controls that skipped the second field grew correctly.

Across the three runs the 2,018 pairs of saved files matched part for part. I checked the stored numbers, missing cells and 5,188 summary results per build. The blocked C1 has a single-cell array reference, `#VALUE!` and value metadata pointing to [error type 8](../../../crates/calc-doc/src/load/metadata.rs#L376-L391), which means `#SPILL!`. The original formula remains in the file.

## Run the case and model

```sh
cases=docs/reviews/codex/cases
bash "$cases/entry.sh" split_guard target/split-guard
lean "$cases/SplitGuard.lean"
mkdir -p target/split-model
cp "$cases"/SplitGuard.{tla,cfg} target/split-model/
(cd target/split-model && tlc -workers 1 SplitGuard.tla)
```

The [short case](cases/entry.rs#L4858-L4903) uses the native workbook port on Linux, not browser input or live Excel. Only its final comparison failed, including on a clean build of [8b96da2b2](https://github.com/DnaCalc/DnaCalc/commit/8b96da2b2efd2419010211e0041321c3b2ecec32). Undo restored both observations. Redo and reopening reproduced both losses.

TLC reports `SameNumber` violated. In the copied configuration replace `SameNumber` with `SameSum` for the second trace. Set `CheckShown = TRUE` and list `Restore Skipped Stop SameNumber SameSum` to check the Windows rule. All five invariants and completion passed in 2,880 states. The 1,152 native replays on `10abf90b0` agreed: 936 accepted splits, 72 warnings about separate formulas and 144 array refusals. All 3,456 saved summary results matched.
