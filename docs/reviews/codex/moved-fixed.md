# Reopening changes what a new formula reads after a column deletion

**Open · 2026-12-29 · DNA Calc**

Delete a column in manual mode and enter a formula. It shows **111**. Do exactly the same thing just after opening a saved copy and it shows **99**. Both copies have the same starting numbers and formulas. Calculate hides the difference.

## Reproduce with two arrays

1. Enter `=SEQUENCE(1,2,11,3)` in A1. It fills A1:B1 with 11 and 14. Enter `={41;47}` as one fixed array in C1:C2. Calculate.
2. Switch to manual calculation and turn off calculation before saving. Save as XLSX. Continue in the same workbook for the first run. Reopen the saved copy without calculating for the second.
3. Delete column B. The fixed array now fills B1:B2 with 41 and 47. Enter `=IFERROR(A1,-1)+100` in F1. Then Calculate.

| Before deleting B | A1 after deletion | New F1 | A1 and F1 after Calculate |
|---|---|---:|---|
| Continue in the same workbook | 11 | 111 | #SPILL!, 99 |
| Reopen | #SPILL! | 99 | #SPILL!, 99 |
| Reopen and Calculate first | 11 | 111 | #SPILL!, 99 |

A1 and F1 are marked stale before Calculate. F1 had no previous value to keep. With **two separate formulas** `=41` and `=47` in place of the fixed array, or the two numbers typed in, all three paths show #SPILL! and 99 immediately. Omitting the save altogether gives the first row.

The [loaded and reopened rules](../../design/workbook-fuzzer.md#L41-L54) require the same edits to give the same results. This is a difference in displayed numbers, not just their origin. The fixed array occupies B1 in every run. The controls and the host's [manual handling of blocked spills](../../../crates/calc-host/src/session.rs#L4057-L4078) point to 99. The inconsistency alone violates the rules. No Excel observation of this deletion is assumed.

## Run the comparison

From the root, run each check on [the case](cases/moved-fixed.json). Both exit 1 after step 2: A1 is `n:4026000000000000` versus `e:2045`. The values command shows the uninterrupted run, including F1 changing from `405bc00000000000` to `4058c00000000000`.

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- check docs/reviews/codex/cases/moved-fixed.json --property loaded
cargo run --locked -p workbook-cases --bin workbook-fuzz -- check docs/reviews/codex/cases/moved-fixed.json --property reopened
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values docs/reviews/codex/cases/moved-fixed.json --count 0 --out target/moved-fixed.txt
cat target/moved-fixed.txt
```

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1. Also compared the paths directly in HostSession. No randomness. Deleting rows before a horizontal fixed array gave the same kind of difference. No matching prior review or tracker case found. Here both edits succeed (unlike dc-v3ikr.53), neither result is empty and no Undo is needed (dc-v3ikr.55).

**Hypothesis:** when [moving calculated results](../../../crates/calc-engine/src/state.rs#L2779), [insert_apart](../../../crates/calc-engine/src/spill.rs#L461-L471) keeps fixed arrays first. It can omit the dynamic spill before the [host scans for a collision](../../../crates/calc-host/src/session.rs#L4204-L4218), while the cached array is still visible to that scan on a fresh open. Check [restoring results](../../../crates/calc-engine/src/state.rs#L1985) the same way. Reviewed `3d0cef0dc` and `82241334c`.
