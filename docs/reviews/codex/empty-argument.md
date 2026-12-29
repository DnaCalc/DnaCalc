# OK with no edit changes a lookup and doubles an average

**Open · 2026-12-29 · DNA Calc**

Opening Function Arguments to inspect a lookup, then choosing OK, can turn a missing price into **12**. The item isn't in the price list. The change survives saving and reopening.

## One cell is enough

Enter `=AVERAGE(2,)` in A1. It shows 1. Select it, press Shift+F3 and choose OK without changing any field. A1 now shows **2**. The formula bar has lost the last comma.

For the lookup, replace A1 with `=VLOOKUP(2,{1,12;3,8},2,)`. Only items 1 and 3 have prices. Put `=IF(ISNUMBER(A1),175,0)` in A2 and `=FORMULATEXT(A1)` in A3. Repeat with Cancel first, then OK.

| A1 as entered | A1, A2 before and after Cancel | A1, A2 after OK and on XLSX reopen | A3 after OK |
|---|---|---|---|
| `=VLOOKUP(2,{1,12;3,8},2,)` | #N/A, 0 | 12, 175 | `=VLOOKUP(2,{1,12;3,8},2)` |
| `=AVERAGE(2,)` | 1, 175 | 2, 175 | `=AVERAGE(2)` |
| `=IF(FALSE,1,)` | 0, 175 | FALSE, 0 | `=IF(FALSE,1)` |
| `=IF(FALSE,1,0)` | 0, 175 | 0, 175 | unchanged |
| `=IF(TRUE,,19)` | 0, 175 | 0, 175 | unchanged |

**Expected:** accepting unchanged fields preserves the formula's meaning. In each failing row DNA Calc itself distinguishes the two forms. The original result returns on Undo. Redo restores the altered result. Neither an explicit zero at the end nor an empty argument in the middle has this problem. No assumption about how Excel displays the dialog is needed.

## Run it

```sh
bash docs/reviews/codex/cases/empty-argument.sh target/arguments
```

The [case](cases/empty-argument.sh) uses the [native page with the workbook service](../../../apps/dna-shell/tests/page/mod.rs#L48-L84). It checks types, numeric bits, errors and formula text, exercises history and reopening, then fails listing the three changed formulas. Verified on isolated clean DNA Calc `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux x86-64, Rust 1.94.1, default blank workbook, automatic calculation, no random input. The IF case also reproduced by clicking in Chromium on `2c1d3a83c`. No Excel run.

**Hypothesis:** [opening the dialog](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L264-L282) fills both existing arguments and spare boxes. [Rebuilding the call](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L323-L329) discards every trailing empty box. [OK](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L351-L365) enters that new text. The [test for clearing fields](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L624-L635) deliberately removes arguments **after edits**. Here nobody cleared a field. Check the preview and a change to an earlier argument too. Reviewed `dae534567` and `807016612` (dc-sei2d). No matching prior report found.
