# The save check stops at a required zero before testing recalculation

**Open · 2026-12-29 · review tooling**

The workbook fuzzer reports a save failure and skips its recalculation check when the writer correctly stores zero for a tiny formula result. The saved workbook calculates back to the original bits. This happens with one formula, automatic calculation and no edits.

## Reproduce

From the DnaCalc root, with Bash, jq and Rust, run the [one-cell case](cases/display-twin.sh). Each command exits 1 on the second workbook only.

```sh
bash docs/reviews/codex/cases/display-twin.sh save
bash docs/reviews/codex/cases/display-twin.sh loaded
```

The script keeps just Grid!B1 from [ms-reopen-fresh](../../../crates/calc-host/tests/fixtures/engine/ms-reopen-fresh/scenario.json) and changes both exponents in the control. These are the binary64 values, in hexadecimal.

| B1 | Calculated | XLSX cache | Rebuilt | `save` |
|---|---|---|---|---|
| `=1.5*2^-1021-2^-1021` | `0010000000000000` | `0010000000000000` | `0010000000000000` | Two comparisons, agrees |
| `=1.5*2^-1022-2^-1022` | `0008000000000000` | `0000000000000000` | `0008000000000000` | “saved and opened: value of Grid!B1” |

**Expected:** check the cache against the writer's rule, then check the recalculated result against the original calculation. The second result is subnormal, meaning nonzero but smaller in magnitude than the smallest normal number. The [XLSX writer](../../../crates/calc-doc/src/save/sheet.rs#L733-L738) and its [test](../../../crates/calc-doc/src/save/sheet.rs#L1787-L1804) require a zero cache for it. The [fuzzer contract](../../design/workbook-fuzzer.md#what-is-checked) calls for the saved workbook to calculate to the same values. A correct cache alone cannot establish that.

## What the files contain

I saved both books separately through `HostSession`, using the same Grid sheet, en-US, automatic calculation and clock 46000.5. Both SHA-256 digests matched the script's `workbook-fuzz values` output. The second file's digest was `d3fdb184bd961c856e70d50e7e1c3fb9757b2937254ebf279b29a3ae4d87a967`. Its worksheet XML kept the formula and `<v>0</v>`. On two fresh opens the host reported `FileCached` zero. Calculate on one and Rebuild on the other both produced `Calculated` `0008000000000000`. Reversing the subtraction reproduced the warning, zero cache and recovery of `8008000000000000`. Both signs of the smallest normal passed.

The [Excel recording](../../../crates/calc-host/tests/fixtures/engine/ms-reopen-fresh/excel.json#L5-L21) shows zero on opening and `0008000000000000` when B1 itself is calculated at step 5. The [known differences on opening](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#when-a-saved-zero-changes-a-spill-after-reopening) remain separate. The save check also failed on `ms-reopen-live`, `ms-reopen-volatile-source` and `ms-reopen-volatile-array`, where all 196 formula readings matched under the recorded scenario rules.

## Where the check ends

The [save loop](../../../tools/workbook-cases/src/fuzz/properties.rs#L1713-L1743) visits the uncalculated workbook first. Its [comparison](../../../tools/workbook-cases/src/fuzz/run.rs#L795-L815) compares the number strings directly. On a difference the loop returns before `calculate-rebuild`. The [loaded route](../../../tools/workbook-cases/src/fuzz/run.rs#L566-L575) reports the same pair before any step. Check `reopened` separately: in Manual, an edit can actually read the saved zero and change a dependent. That difference should remain visible.

Reproduced on clean isolated `ad16559e5643925bab657f9d831cab684c4ffb35`, Linux x86-64, Rust 1.94.1, default fuzzer settings, no random input. Of 15 `ms-reopen-*` cases, 13 triggered `save` and 12 triggered `loaded`. The three `reopened` differences during range calculation are not counted as new defects. Neither this test nor the warning needs the [display comparison](display-twin.md).
