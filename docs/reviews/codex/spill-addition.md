# A sum keeps 108 after 7 changes to 47

Two lists take turns filling B2. Both put 101 there. After the switch, changing E2 from 7 to 47 leaves `=B2+E2` at **108 instead of 148**, even after saving, reopening and rebuilding. Making the same edits in reverse order saves 148. The two XLSX packages differ only in the stored result of that addition.

This extends the [recorded problem with two lists exchanging B2](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#when-a-tiebreaker-refers-to-the-result). It is not a separate count. The [Windows Excel recording](../../../crates/calc-host/tests/fixtures/engine/ms-rankties-splits/excel.json) shows the change of list at step 2. The addition, second edit and reopening below are independent DNA Calc checks. I did not run Excel.

## Reverse two edits

On a blank sheet with automatic calculation and iteration off, enter these cells in order:

| Cell | Entry |
|---|---|
| D1 | `2` |
| E2 | `7` |
| A2 | `=SEQUENCE(1,3-D1,100)` |
| B1 | `=SEQUENCE(D1,1,A2)` |
| F2 | `=B2+E2` |

Change D1 to 1. The column starting at B1 now needs one cell. The row starting at A2 needs two. Neither formula reads B2 or F2, and A2 always starts at 100. In either arrangement B2 is the second number, 101. Change E2 to 47, then save as XLSX and reopen. Repeat on a fresh sheet, changing E2 first.

| Edit order | B2 | E2 | F2 live and after reopening | How DNA Calc got F2 |
|---|---:|---:|---:|---|
| D1 then E2 | 101 | 47 | 108 | Kept the previous answer |
| E2 then D1 | 101 | 47 | 148 | Kept the answer from before the switch |
| Either order, using `100` in place of `A2` in B1 | 101 | 47 | 148 | Calculated it |

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh sum_after_spill_exchange target/spill-addition
```

The [case](cases/entry.rs#L1953-L1998) uses Classic's workbook port and checks the two inputs, formula, result and [circular-reference flag](../../../crates/calc-engine/src/result.rs#L98-L104). The final assertion fails on a clean isolated Linux x86-64 build of `07b9703acaef2f5a61e5b13712400e78ba8aad81`. In two further pairs, with or without reopening between edits, only `<v>108</v>` versus `<v>148</v>` in F2 differed across all unpacked parts. Both files kept the old column extent `B1:B2` and row extent `A2`. Six control pairs with the reference removed or no switch had identical parts.

## What holds the sum

DNA Calc marks both B2 and F2 as held by the [circular-reference rule](../../../crates/calc-engine/src/recalc.rs#L7638-L7659). The flag explains why the order matters: the sum keeps whichever value it had when D1 changed. `=101+E2` still updates. So does `=IF(D1=1,E2,B2)` when it stops reading B2. Reading A2 instead in `=A2+E2` leaves 107 instead of 147.

**Hypothesis:** A2 [waits for the old occupant of B2](../../../crates/calc-engine/src/recalc.rs#L11067-L11092) while B1 waits for the starting value in A2. That would make a wait for space look like a circular formula. [The save path](../../../crates/calc-host/src/save.rs#L529-L550) writes the result and the spill area. [The first calculation after opening](../../../crates/calc-engine/src/recalc.rs#L11104-L11122) also considers the stored area.

In 64 larger trials the same switch failed in all 16 with a link between the lists and simultaneous changes. All 48 controls worked when the lists used independent starting references or the first list shrank before the second expanded. I varied direction, equal and unequal starts, reopening and Undo followed by Redo. In the failing cases, even changing the common starting input after reopening left the old numbers in the saved cells.
