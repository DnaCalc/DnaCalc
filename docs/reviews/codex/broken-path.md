# BreakLink leaves the old price list's path in the saved file

**Open · 2026-12-30 · DNA Calc**

An order has one link to `prices.xlsx`. Break the link before the order's first save. The amount becomes a fixed 34 and `LinkSources` reports no links, even after reopening. **The XLSX still contains the source file's full path and sheet name.** The leftover parts have no connection to the workbook. I found no calculation error from them.

## Break the same link before and after reopening

1. Save `prices.xlsx` with 17 in Sheet1!A1 and leave it open. In a new order enter `=[prices.xlsx]Sheet1!A1*2` in A1.
2. Call `orders.BreakLink orders.LinkSources(1)(1), xlLinkTypeExcelLinks`. Save as `orders.xlsx` and reopen it alone with updates off.
3. Compare the list of links with the parts in the saved file. Repeat with just one change: save, close and reopen the order **before** breaking the link.

| When the link was broken | A1 after reopening | Links listed | Parts left in `xl/externalLinks/` |
|---|---:|---:|---:|
| Before the first save | 34 | 0 | **2** |
| After reopening | 34 | 0 | 0 |

[Microsoft's example](https://learn.microsoft.com/en-us/office/vba/api/excel.workbook.breaklink) explains the conversion to values. The expectation of **zero parts** comes from [DNA Calc's own XLSX save rule](../../../docs/architecture/OBJECT_MODEL.md#L547-L548). There are no other formulas, defined names, charts or rules that need the link. The binary format has a different rule.

## Check the package as well as the macro result

Run the [case](cases/broken-path.txt) from the repository root. The macro checks the amount and `LinkSources`. The last command checks the saved file.

```sh
set -eu
out="$PWD/target/review-broken-path"
export DNACALC_ANSWERS="$out" DNACALC_SAVED=orders.xlsx
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh broken-path "$out"
unzip -Z1 "$out/orders.xlsx"
test -z "$(unzip -Z1 "$out/orders.xlsx" | grep '^xl/externalLinks/')"
```

On clean isolated master `1f58442364ba29018e67f290ee02708e8a335cf1`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, both VBA engines returned `34/True/34/True`. The package check failed. `externalLink1.xml` lists Sheet1 with no prices. `_rels/externalLink1.xml.rels` still names `C:\Users\Browser\Documents\prices.xlsx`. Neither `workbook.xml` nor its relationships refer to the link. The [existing test](../../../crates/calc-host/tests/automation.rs#L1922-L1969) passed. It starts from a file that already has the links. No random inputs or Excel run.

In 256 further two-source orders I broke one link, leaving the other active. All 128 that broke a newly made link kept its unused part and path, including 64 recovery copies. None of the 128 that reopened before breaking it did. All 256 matched their separately entered controls on reopening. I checked the surviving workbook relationship in every file.

**Hypothesis:** [new parts](../../../crates/calc-doc/src/save/external_links.rs#L127-L153) go into the pending changes. [Removing a broken link](../../../crates/calc-doc/src/save/book_settings.rs#L141-L151) looks for parts through the original package's relationships only. That would explain why the workbook reference disappears in both cases but a newly added part survives. Check a new link in a previously saved order too. I found no matching report in either tracker or review.
