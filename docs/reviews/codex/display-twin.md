# The display check compares a calculated number with a blank

**Open · 2026-12-29 · review tooling**

The workbook fuzzer reports a data bar fault on four of the new database scenarios. Its comparison workbook is missing the value under the bar. The warning therefore cannot establish a rendering fault. The discrepancy occurs even without a database, an edit or a file cache.

## Reproduce

From the DnaCalc root, with Rust, Bash and jq, run the [two-cell reduction](cases/display-twin.sh):

```sh
bash docs/reviews/codex/cases/display-twin.sh
```

Keep C3 = 10 and just the C2 formula from each of three fixtures. `workbook-fuzz values` reports these calculated results. The `displays` check exits 1 on the last case.

| Grid!C2 | Value | Comparisons | Result |
|---|---|---:|---|
| `=ROUND(7E+307*2,-308)` | `n:7fe1ccf385ebc8a0` | 1 | Agrees |
| `=10^309` | `e:2036` | 0 | No comparison |
| `=ROUND(8E+307*2,-308)` | `n:7ff1ccf385ebc8a0` | 1 | “a data bar shows other values than the cells” |

For C2 the check prints `Some(0.9)` against `None` for the bar, `Some(NaN)` against `None` for the chart point and `Some(NaN)` against `Some(0.0)` for the list. Both bars for C3 have length 0.9. The full `ms-dbedit-cached`, `-samekey`, `-sameinput` and `-fullfirst` cases give the same warning.

**Expected:** compare the same values or leave this column out. The [comparison contract](../../../tools/workbook-cases/src/fuzz/displays.rs#L19-L21) explicitly excludes a column where a constant cannot represent a value. The [value contract](../../../crates/calc-value/src/value.rs#L930-L945) distinguishes a qualified rounding overflow from an ordinary number even with identical bits. This finding makes no prediction about the correct bar length or Excel's handling of overflow.

## What the second workbook contains

The [conversion](../../../tools/workbook-cases/src/fuzz/displays.rs#L29-L40) counts the result as a number before passing its binary64 value to `json!`. With the build's `serde_json` and the bits above, I measured `1e+308` for the first formula and `null` for the last. The [entry reader](../../../tools/workbook-cases/src/scenario.rs#L519-L528) treats `null` as Clear. The [workbook builder](../../../tools/workbook-cases/src/fuzz/run.rs#L446-L459) therefore makes no entry for C2. The [display check](../../../tools/workbook-cases/src/fuzz/displays.rs#L138-L185) still counts the comparison. Check the chart and list comparisons too, since they use that same workbook.

Reproduced on a clean isolated build of `0534775bedf796b5afb47e639b531693aaef93b3`, Linux x86-64, Rust 1.94.1, default fuzzer settings, no generated inputs. The [recorded database differences](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#what-dcount-sees-after-clearing-a-record-growing-a-spill-or-reopening-a-book) concern calculation and saved values. The tracker cases dc-v3ikr.63 and dc-v3ikr.66 concern the bar itself. Here the inputs differ before the comparison.

## The comparison workbook can also turn a number into zero

```sh
bash docs/reviews/codex/cases/display-twin.sh tiny-bars
```

On clean isolated `ad16559e5643925bab657f9d831cab684c4ffb35` with the same settings, keep B1 from [ms-reopen-fresh](../../../crates/calc-host/tests/fixtures/engine/ms-reopen-fresh/scenario.json) and put 0 in B2. B1 calculates `=1.5*2^-1022-2^-1022`, a positive number with bits `0008000000000000`. The chart and list both read that number above zero. In the comparison workbook they both read two zeros. The bar fractions change from 0.9 and 0.1 to 0.9 and 0.9. The checker reports the bar. Changing both exponents to −1021 makes the displays agree.

The [constant write](../../../crates/calc-host/src/command.rs#L345-L353) deliberately changes a subnormal number to zero. Even supplying those exact bits as a constant, `=B1*2^1022` gave 0 instead of the formula version's 0.5. The control gave 1 both ways. This also affects `ms-reopen-anchor`, `-child`, `-together` and `-volatile-array`. No save is needed to change the comparison input. This extends the same report about comparing different values.
