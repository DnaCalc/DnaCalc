# INDIRECT reads one site's count four times

**A relative name for a whole column works in `SUM(BirdBand)` but loses its offset in `SUM(INDIRECT("BirdBand"))`.** Four sites give 29, 11, 47 and 29. The second formula reports 29 for every site. Both totals are 116. Change only the first count to 41 and the second total jumps to **164 instead of 128**, even after a full calculation and reopening. Whole rows fail too.

If the name is known, use it directly. Where the sheet must choose a name by text, a **separate name** for the full rectangle worked in these tests. Changing just the spelling in the existing definition left the original spelling in the file in both directions.

## Reproduce with two names and one selector

1. On Sheet1 enter 29 in each of H1:K1. With A1 active, define two workbook names. `BirdBand` refers to `=Sheet1!H:H` and `BirdFull` to `=Sheet1!H$1:H$1048576`. Neither fixes column H. Enter `BirdFull` in F6.
2. Enter `=SUM(BirdBand)` across A1:D1 and `=SUM(INDIRECT($F$6))` across A2:D2. In E1 and E2 sum the four cells to the left. Both rows give four 29s and 116.
3. Change F6 to `BirdBand`, then I1 to 11 and J1 to 47. Save a copy and reopen. Change H1 to 41, calculate fully and reopen another copy. Finally change F6 back to `BirdFull`.

| Last change | Direct counts | INDIRECT counts | Direct total | INDIRECT total |
|---|---|---|---:|---:|
| F6 selects BirdBand | 29, 29, 29, 29 | 29, 29, 29, 29 | 116 | 116 |
| I1 becomes 11 | 29, 11, 29, 29 | 29, 29, 29, 29 | 98 | 116 |
| J1 becomes 47 | 29, 11, 47, 29 | 29, 29, 29, 29 | 116 | 116 |
| H1 becomes 41 | 41, 11, 47, 29 | 41, 41, 41, 41 | 128 | 164 |
| F6 selects BirdFull | 41, 11, 47, 29 | 41, 11, 47, 29 | 128 | 128 |

The selector isn't necessary. On a fresh sheet with A1 active define `BirdBand` as `=Sheet1!C:C`. Enter 11 in E1 and `=SUM(INDIRECT("BirdBand"))` in C1. The offset is two columns to the right, so the direct formula reads E. **INDIRECT reads C, including itself.** DNA Calc marks the result as held by its circular calculation rule and keeps zero when E1 changes to 47. Calculation and reopening leave zero. The direct formula and a separately defined `=Sheet1!C$1:C$1048576` both follow 11 to 47. Transposing the test to A3, A5 and `3:3` gives the same result.

## The spelling changes the reference point

The [rule for names in INDIRECT](../../../crates/calc-fml/src/reference/text.rs#L316-L326) says to measure relative coordinates from A1 and apply them at the calling cell. The recorded Excel example there covers a single cell. We have [asked about whole rows and columns separately](excel-questions/relative-band.md). The evidence here is a disagreement within DNA Calc.

1. [Name Manager](../../../apps/dna-kit/src/name_manager.rs#L188-L206) [submits](../../../apps/dna-kit/src/name_manager.rs#L136-L145) the same name changes as the workbook test.
2. [The name lookup](../../../crates/calc-fml/src/reference/text.rs#L362-L375) chooses A1 only if [the text scan](../../../crates/calc-fml/src/reference/text.rs#L441-L483) finds letters **and** digits in one coordinate. `H$1` qualifies. `H:H` and `8:8` do not. Those use the caller itself as the base.
3. For a formula in B2 the [parser](../../../crates/calc-fml/src/reference/notation.rs#L158-L165) then measures H from B, six places rather than seven. [Placing the reference](../../../crates/calc-fml/src/reference/text.rs#L758-L780) adds those six back to B and gets H instead of I. The same cancellation occurs at every caller.

In 36 small trials `INDEX`, `SUM` and `MIN(COLUMN(...))` or `MIN(ROW(...))` distinguished the wrong address from a summation error. With `D:D`, the direct column numbers were 4, 5, 6 and the indirect ones were 4, 4, 4. `D:E` and `$D:E` also lost movement. Fully fixed `$D:$D`, explicit rectangles and their row counterparts agreed. This concerns a **name** containing a relative reference. The string `"H:H"` passed directly to INDIRECT denotes H itself.

## What TLC found after the first worksheet failed

Reading the reference code suggested the discrepancy. A worksheet confirmed it. I then gave [TLC](cases/RelativeBand.tla) both lookup rules and asked whether checking the first site, last site and sum would catch every wrong row. **Before the four-site replay, TLC chose `0, 2, 7`: switch the name, lower site two, raise site three.** Those three checks all pass again. The counts in the middle are both wrong. The search did not discover the parser rule.

With `SpotCheck` left out, TLC generated all 72 orders of the selector change and the two edits to distinct sites. With `Relative = TRUE` and `Exact` added, all three invariants and completion passed in 122 states. I replayed each order with both axes and both workbook and sheet scope. The column test also compared `SUM(INDIRECT("Sheet1!"&$F$6))` and `INDEX(INDIRECT($F$6),1,1)`. The row test used `8:8` and `$A8:$XFD8` and transposed the cells.

On each of two builds all 57,600 calculated readings in 2,880 states matched the model, including Undo, Redo, full calculation, switching back and rebuilding saved copies. **All 288 short-name endings had wrong sites.** For each indirect formula that meant 720 wrong counts, 144 right totals and 48 cases with both endpoints and total right. All 288 full-name controls agreed with the direct results.

The 576 pairs of XLSX files matched part for part. I checked 1,152 name definitions and 11,520 saved formula results per build. Across the three indirect formulas the files held 2,160 wrong counts and 432 wrong totals. **Changing only the selected name's definition in `xl/workbook.xml` restored all 288 bad files and broke all 288 controls** on rebuilding. No worksheet input, formula or cached value changed in that experiment.

## A correct total can hide 128 wrong counts

[Lean](cases/RelativeBand.lean) proves the arithmetic for any positive number of pairs. If the low and high counts differ equally from the first count, replacing both with that first count preserves the sum. Counting the second site in each pair twice distinguishes the reports. Lean does not model the worksheet parser.

I tried one through 64 pairs in powers of two, with low and high counts of 11 and 47, 0 and 14, or 39 and 41. With 130 sites and a starting count of 29, both totals were 3,770. The weighted interior totals were **6,720 and 5,568**. Across 84 trials I checked 12,864 calculated readings before and after reopening. The short definitions gave 1,524 wrong interior counts on reopening. I found the same 1,524 wrong results in the saved worksheets. Every expanded control agreed.

## Run the case

The [workbook test](cases/entry.rs#L4973-L5017) uses native Linux workbook commands and [rebuilds each copy](cases/entry.rs#L2213-L2220). The two full replays ran on isolated [8b96da2b2](https://github.com/DnaCalc/DnaCalc/commit/8b96da2b2efd2419010211e0041321c3b2ecec32) and [e89f91945](https://github.com/DnaCalc/DnaCalc/commit/e89f91945b4c02d3883121320e8bb64b080e67c1). The larger pairs, circular calculation and definition-only checks ran on the latter. The short case also failed on fresh isolated builds of [2ed9a60e5](https://github.com/DnaCalc/DnaCalc/commit/2ed9a60e5f5e3dab36b4cd4429293e45a196695d) and [b66f46f90](https://github.com/DnaCalc/DnaCalc/commit/b66f46f90e4bb5e4373346adf29633a67a616599). No browser or live Excel.

```sh
cases=docs/reviews/codex/cases
RUST_MIN_STACK=16777216 bash "$cases/entry.sh" relative_band target/relative-band
lean "$cases/RelativeBand.lean"
mkdir -p target/band-model
cp "$cases"/RelativeBand.{tla,cfg} target/band-model/
(cd target/band-model && tlc -workers 1 RelativeBand.tla)
```

On the affected builds the test fails only the last comparison, after checking both direct rows and the full-name control. TLC reports `SpotCheck` violated. Set `Relative = TRUE` in the copied configuration and append `Exact` to the `INVARIANTS` line to check the alternative.
