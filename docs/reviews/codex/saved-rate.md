# An XLSB total of three prices reopens with just one

**Open · 2026-12-30 · DNA Calc**

Replace one total with another that uses a worksheet name. DNA Calc shows **58** and saves 58 as the last result. Open the saved XLSB and recalculate. The formula now shows an extra `@` and gives **20**. Changing the first price no longer affects the total.

## Replace the total in H5

1. Open a copy of [features.xlsb](../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsb). The [fixture](../../../crates/calc-doc/tests/fixtures/dc_5sr/make-fixture.ps1#L52) already defines `Rate` as 0.05 for the workbook. On `Other Sheet` define a second `Rate`, local to that sheet, referring to `='Other Sheet'!$D$4:$D$6`.
2. On that sheet put 7, 19 and 29 in D4:D6 and `=SUM(D4:D6+2)` in H5. Save a copy in the same format and reopen. H5 gives 61.
3. Type `=SUM(Rate+1)` in H5. It gives 58. Undo gives 61 and Redo gives 58. Save another copy, reopen and rebuild the calculation.

| Change in step 1 or 2 | H5 before saving | After reopening XLSB | After reopening XLSX |
|---|---:|---:|---:|
| None | 58 | **20** | 58 |
| Use `OrderCost` for the local name and in step 3 | 58 | 58 | 58 |
| Start H5 at `=3+4` | 58 | 58 | 58 |

**Expected:** the [save rule](../../design/workbook-fuzzer.md#L43) requires the same formula and calculated value. The local range gives 8 + 20 + 30 = 58. Only the first XLSB now shows `=SUM(@Rate+1)`, which takes D5 alone. Neither the name nor the prices changed. The [scope recording](../../../crates/calc-host/tests/fixtures/engine/creator-bind-shadow/scenario.json) compares two single cells and does not test a binary save.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh saved_rate target/saved-rate
```

The [case](cases/entry.rs#L1285) fails on clean isolated DNA Calc `8c25b1dd741f06bb030307e07819aa06b5cf5530`, Linux x86-64, Rust 1.94.1, automatic calculation, fixed data, no seed. It uses the host entry and Save Copy commands, checks formula text and calculated number bits, and runs the same steps on the [XLSX twin](../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx). No live Excel run.

Ordinary Save without Undo or Redo failed too. In 64 trials with one and four workers, automatic and Manual after Calculate, with and without an unrelated edit, 16 XLSB copies differed. Eight had the workbook `Rate` and eight had a constant of the same name on another sheet defined first. Changing D4 to 41, undoing, redoing, changing D5 to 31 and reopening again gave **20, 20, 20, 20, 32, 32** from the first reopen, versus **58, 92, 58, 92, 104, 104**. All 32 XLSX trials and the 16 XLSB controls with a unique name or the local range defined first agreed with the live workbook. Explicitly qualifying `Rate` with the sheet in two separate XLSB trials refused the save (dc-snz.14).

## The saved cell loses its array records

In `xl/worksheets/sheet2.bin`, H5 starts with `BrtCellMeta`, `BrtFmlaNum` and `BrtArrFmla` over H5 alone. After the edit only `BrtFmlaNum` remains for that cell, with 58 in its cache. The unique-name control keeps all three records. The XLSX twin keeps `<f t="array" ref="H5">SUM(Rate+1)</f>`.

**Hypothesis:** [entry looks up the local definition first](../../../crates/calc-host/src/session.rs#L3774-L3818). The [binary edit writer](../../../crates/calc-doc/src/save/mod.rs#L1340-L1379) asks for the [first matching spelling](../../../crates/calc-doc/src/save/file_form.rs#L83-L98) without checking scope. The [check for a new array](../../../crates/calc-doc/src/save/mod.rs#L1417-L1433) skips one already covering H5. Writing an ordinary formula there [drops the two records](../../../crates/calc-doc/src/xlsb/write.rs#L328-L359). Check other edits over one-cell arrays, including Fill Down. A copied `=SUM(StockRates+1)` with the name initially set to 19 lost its array form too. Widening the name to D4:D6 after reopening gave 20 instead of the live copy's 58. Counted together. Unlike dc-d0jw9, the main case never changes the name's range and loses a calculated amount. No matching report found in either tracker or previous reviews.
