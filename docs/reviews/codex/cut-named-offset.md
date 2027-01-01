# Cutting a formula to the same address on another sheet changes 40 to 82

**A bird count changes even though the observations, offsets and caller's row stay the same.** Undo restores 40. Redo, a full calculation and reopening with a rebuild all give 82. If the intention is to use the offset in the formula's own row, writing `@StepsHere` explicitly gave 82 throughout.

## Move one of two identical sums

1. Start with Sheet1 and a blank second sheet. On Sheet1 put 0 and 1 in A1:A2 and 11, 29 and 53 in B1:B3.
2. Create two names scoped to Sheet1. Define `StepsHere` as `=Sheet1!$A$1:$A$2` and `BirdArea` as `=OFFSET(Sheet1!$B$1,StepsHere,0,2)`. Leave `StepsHere` without a sheet prefix inside OFFSET.
3. Enter `=SUM(BirdArea)` in D2 and E2. Cut D2 and paste at D2 on the blank sheet. Compare it with Sheet1!E2. Save as XLSX and reopen.

| Offsets in BirdArea before Cut | Both sums before | E2 left behind | D2 after Cut | D2 reopened |
|---|---:|---:|---:|---:|
| `StepsHere` | 40 | 40 | **82** | **82** |
| `Sheet1!StepsHere` | 82 | 82 | 82 | 82 |
| `@StepsHere` | 82 | 82 | 82 | 82 |

The first sum includes 11 and 29. The second includes 29 and 53. Reversing A1:A2 reverses the change, from 82 to 40. Changing the outer counts to 71 and 89 after the original cut gives 100 and 118. Both formulas are reading live data.

## Adding the sheet name alone changes the count

[Classic's Cut and Paste](../../../apps/dna-kit/src/paste_special.rs#L680-L698) asks the workbook to move the range. [The workbook](../../../crates/calc-host/src/copy.rs#L1952-L2005) defines `BirdArea` on the second sheet using `Sheet1!StepsHere`. This preserves the reference: there is still only one `StepsHere` and it still refers to Sheet1!A1:A2. The sum should stay the same whichever offset the calculation uses.

One sheet suffices. Editing only `BirdArea` to add `Sheet1!` before `StepsHere` changed D2 from 40 to 82. Removing it changed 82 to 40. `=SUM(StepsHere)` and `=SUM(Sheet1!StepsHere)` both gave 1 throughout. The saved definitions and results confirmed both changes.

The [compiler change](https://github.com/DnaCalc/DnaCalc/commit/2f8b6e29b806adca4742fedc020cc925cff60219) makes [OFFSET inside a name](../../../crates/calc-fml/src/eval/compile.rs#L1687-L1696) select one offset by position for a range or a [reference with a sheet prefix](../../../crates/calc-fml/src/syntax/parser.rs#L1144-L1156). The same test skips a bare name and a parenthesized expression. Even putting parentheses around `Sheet1!$A$1:$A$2` changed D2 from 82 to 40.

The same condition covers the column offset, height and width. For example, put 1 and 2 in A1:A2 and define `BirdArea` as `=OFFSET(Sheet1!$B$1,0,0,StepsHere,1)`. Cutting D2 changed the height from one row to two. The count went from 11 to 40. Swapping 1 and 2 made it fall from 40 to 11. Transposing the example and using the width instead gave the same changes.

The [recorded Windows Excel case](../../../crates/calc-host/tests/fixtures/engine/ms-lastrows-location/scenario.json#L17-L40) uses the range directly. [Excel took the second offset in row 2](../../../crates/calc-host/tests/fixtures/engine/ms-lastrows-location/excel.json#L3-L6). The [question for Excel](excel-questions/cut-named-offset.md) is what it does with a name in that position. The regression here is the change on Cut, independent of which result Excel chooses.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh cut_named_offset target/cut-named-offset
```

The [case](cases/entry.rs#L3057-L3108) checks calculated values, unchanged formula text, Undo, Redo and reopening with a rebuild. It passed on `6d0093030`. Its final comparison failed at `2f8b6e29b` and on clean isolated builds of `448c1aee7` and `5a2d843b7b4a386e468322459263c9374d3b978b`. The earlier build kept both plain and qualified names at 40. This does not establish that its treatment of a direct range was correct.

In 192 trials per build, no move changed the result on the parent. All 32 moves with a bare name changed it on the three later builds. The 160 controls kept it. Tested both offset orders, vertical and horizontal ranges of one or two counts, Automatic and Manual with Calculate, and reopening before or after Cut. Checked 1,536 states per build. All 480 unpacked XLSX files from the change matched both later builds part for part. Compared with the parent, only worksheet results differed.

In 192 more trials on each of `448c1aee7` and `5a2d843b7`, using the range for height or width instead, the same 32 moves changed results. Checked 960 formulas, 1,344 definitions and 2,400 inputs in 480 files per build. Linux x86-64, Classic's workbook port. No browser or live Excel run.
