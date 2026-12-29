# Reopening in Manual lets an invalid amount through a Stop rule

**Open · 2026-12-29 · DNA Calc**

The sheet shows 2 and 4. Before the first Calculate, the drop-down offers neither, and typing **77** succeeds. Save, reopen and calculate: **77 is still there** and the workbook's own audit marks it invalid. A whole-number or decimal maximum read from a formula cell also lets 77 through.

## Reproduce

Run the [case](cases/entry.rs#L145) with Bash, Rust and jq from the DnaCalc root. It uses the workbook requests for [a single typed entry](../../../apps/dna-skin-runtime/src/client.rs#L1608-L1615) and [the Classic drop-down](../../../apps/dna-grid/src/column_entries.rs#L201-L219), without driving the browser.

```sh
bash docs/reviews/codex/cases/entry.sh manual_list
```

1. In a new workbook enter `=1+1` in A1 and 4 in A2. Give B1 a List rule with source `=$A$1:$A$2`, in-cell drop-down and Stop alert on.
2. Switch to Manual. Save as XLSX and reopen as the first workbook. Without calculating, check the list in B1 and type 77 there.
3. Save again, reopen and calculate. Check B1 and its validation status.

| A1 | When entering 77 | List returned | Decision |
|---|---|---|---|
| Literal 2 | Reopened | 2, 4 | Refused |
| `=1+1` | Before saving | 2, 4 | Refused |
| `=1+1` | Reopened, Calculate first | 2, 4 | Refused |
| `=1+1` | Reopened, before Calculate | Empty | Accepted and saved |

**Expected:** offer 2 and 4 and refuse 77 in all four cases. The [Classic guide](../../user/classic-grid.md#18-data-validation) says Stop rejects an invalid single-cell entry. The [Manual calculation test](../../../crates/calc-host/tests/manual_calculation.rs#L315-L353) requires the displayed values. Neither the formula nor its result changes here. The case checks both numbers by bits and reads the complete rule back before each entry. Only the failing row reports A1 as `AsSaved` rather than a literal or a calculated result. No stale input edit, spill, blank source cell or macro is needed.

## Controls and scope

On the [features twins](../../../crates/calc-doc/tests/fixtures/dc_5sr), I entered values directly through `HostSession` without asking for the drop-down. I saved and reopened each accepted result in its original format and rebuilt. Of 240 entries, **six** stored an invalid number: the list, Whole Number ≤ `=$H$40` and Decimal ≤ `=$H$40` in each of XLSX and XLSB. H40 held `=1+1`, H41 held 4 and the target was P42. All six needed Manual and entry before Calculate. With a literal maximum of 2 or a custom rule `=P42<=$H$40`, 77 was refused. All 80 entries of `=77` were refused and all 80 entries of 2 were valid. Automatic calculation and calculating first in Manual also worked.

Reproduced on clean isolated master `0534775bedf796b5afb47e639b531693aaef93b3`, Linux x86-64, Rust 1.94.1, default open and save settings in the case, no random input. Excel was unavailable. The earlier dc-agj9n concerned a **populated** list after changing an input in an open book. Here the list disappears on reopening with no change to any input. This is also distinct from [the repaired App case](entry-formula.md), which needed a formula as the entry.

## Where to look

**Hypothesis:** the check reads published results when only file values are available. [The list](../../../crates/calc-host/src/validation.rs#L409-L438) and [the numeric bound](../../../crates/calc-host/src/validation.rs#L960-L982) use `PublishedValues`. [The engine distinguishes that from displayed values](../../../crates/calc-engine/src/detached.rs#L40-L51), which can include file caches. [Manual entry](../../../crates/calc-host/src/validation.rs#L569-L573) skips candidate calculation for a typed number. A missing bound or list [allows the entry](../../../crates/calc-host/src/validation.rs#L637-L665), while [the picker](../../../crates/calc-skin-host/src/query.rs#L158-L170) returns an empty list. Check date, time and text length limits too. The separate [audit](../../../crates/calc-host/src/validation.rs#L987-L997) calls for current answers, so the case checks it only after calculation.
