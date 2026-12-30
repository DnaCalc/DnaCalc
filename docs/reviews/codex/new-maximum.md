# Changing only the maximum leaves the old one in force

**Open · 2026-12-30 · DNA Calc**

A macro lowers the maximum for one payment from 70 to 17. The call succeeds but the rule still admits 40. The saved workbook contains **a payment of 40 instead of 0** and still allows up to 70.

## Reproduce

From the DnaCalc root, run the [one-cell case](cases/new-maximum.txt) with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh new-maximum
```

1. Set A1 to 40 and give it a Whole Number rule allowing 5 through 70. Set `v` to A1's validation.
2. Run `v.Modify xlValidateWholeNumber, xlValidAlertStop, xlBetween, , 17`. Leave the minimum alone. Calculate fully and read both bounds and `v.Value`.
3. Start C1 at 0. Copy A1 to it only if `v.Value` is True. Save an XLSM copy and reopen.

| Modification | Bounds after the call and on reopening | Is 40 valid? |
|---|---|---|
| Specify both bounds, 5 and 17 | 5 to 17 | False |
| Specify only 17 in the fifth position | 5 to **70** | True |
| Specify only `Formula2:=17` | 5 to **70** | True |

**Expected:** 17 must become the upper bound. [Microsoft's Modify remarks](https://learn.microsoft.com/en-us/office/vba/api/excel.validation.modify#remarks) explicitly allow “Formula1 or Formula2, or both” for Whole Number. The parameter table says `Formula2` supplies the second part for Between and Not Between. Even without assuming what happens to an omitted minimum, the supplied 17 never appears. No live Excel run.

Both VBA engines returned `5:70:True/5:70:True/40:5:70:True` on clean isolated master `402f727bf3cd8419baee6bbd8316ecd7170689eb`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no seed. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `ceiling.xlsm`. The sheet XML contains 40 in C1 and a single Between rule on A1 with `formula1` 5 and `formula2` 70.

## A constant and a cell reference both disappear

Of 48 trials per engine, all 24 requests to change just the second bound failed. All 24 controls agreed, either specifying both bounds or repeating the old maximum. Tested a constant and `=$B$1`, Whole Number, Decimal and Text Length, Between and Not Between. Not Between reversed the error: the changed rule should admit 40 but rejected it.

## Changing only the minimum raises error 1004

The [second case](cases/new-maximum.txt#L17-L29) starts with the same rule and raises the minimum from 5 to 50. On clean `b0b87f6fee8863899045c6f8ca93e550f4ccd158`, both engines reproduced the silent maximum failure above, then returned `1004:5:70:True/50:70:False`. The four-argument call failed and kept the old rule. Supplying the unchanged maximum as well worked. A separate `Formula1:=50` call also raised 1004. Unlike the silent maximum failure, the caller can detect this one.

**Hypothesis:** [the missing Formula1 branch](../../../crates/calc-host/src/automation/range_rules.rs#L429-L443) restores both old formulas and returns without reading the fifth argument. With only Formula1 present, [the full rule builder](../../../crates/calc-host/src/automation/range_rules.rs#L367-L377) requires both bounds. No partial range or relative reference is involved, unlike [the next row's limit](row-limit.md). I found no matching report in either tracker or the reviews.
