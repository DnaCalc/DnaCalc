# An exact search for a total also replaces a single price

**Open · 2026-12-30 · DNA Calc**

Classic's Find All lists two different formulas. Searching for the entire formula without `@` matches both. Replace All then overwrites a price of **20** with **55**, even after saving and reopening.

## Search for each formula in the list

1. On a blank sheet enter 7, 19 and 29 in A2:A4. Type `=SUM(@A2:A4+1)` in C3 and `=SUM(A2:A4+1)` in D3.
2. Select C3:D3. Look in Formulas, within the sheet, by rows, with Match case on. Find All for `SUM` shows the two entries above, worth 20 and 58 respectively.
3. Turn on **Match entire cell contents**. Try each entry, including its `=`. Keep C3:D3 selected.
4. Replace All for `=SUM(A2:A4+1)` with `=SUM(A2:A4)`. Undo, Redo, save as XLSX, reopen and rebuild.

| Action | Expected | Observed |
|---|---|---|
| Find `=SUM(@A2:A4+1)` | C3 | No match |
| Find `=SUM(A2:A4+1)` | D3 | C3 and D3 |
| Replace All | 20, 55 | 55, 55 |
| Undo | 20, 58 | 20, 58 |
| Redo and reopen | 20, 55 | 55, 55 |

The [search contract](../../../crates/calc-skin/src/find.rs#L28-L52) calls the Formula column the entry. Neither search contains a wildcard. The [Classic smoke test](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L17070-L17092) expects a whole-cell formula search to find the authored expression. Here the `@` selects A3, so C3 uses 19 + 1. D3 adds 1 to each of three prices. Only D3 should become 7 + 19 + 29. With `=SUM(A3+1)` in C3 instead, both searches find just the right cell and the reopened numbers are 20 and 55.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh find_total target/find-total
```

The [case](cases/entry.rs#L1226) fails on a clean isolated build of DNA Calc `8c25b1dd741f06bb030307e07819aa06b5cf5530`, Linux x86-64, Rust 1.94.1, automatic calculation, no seed. It uses the [queries and edit sent by Classic](../../../apps/dna-kit/src/dialogs/find_replace.rs#L203-L228), checks both complete match lists, verifies Undo and Redo, then checks recalculated number bits. No Excel run or claim about Excel's search behaviour.

In a wider check, swapping the two columns and reopening before searching made no difference. All 12 trials with a direct range, sheet qualifier or workbook name overwrote the price. All four `A3` controls kept it. Whole searches for `=SUM(B2#)` and `=ROWS(SEQUENCE(3))` also missed their own entries.

**Hypothesis:** [Find matches](../../../crates/calc-skin-host/src/find.rs#L72-L79) and [Replace All searches again](../../../crates/calc-host/src/search.rs#L560-L573) using [stored formula text](../../../crates/calc-host/src/search.rs#L187-L220). The [list](../../../crates/calc-skin-host/src/find.rs#L95-L119) uses the [formula bar text](../../../crates/calc-host/src/shown.rs#L22-L35), which restores `@` for an ordinary formula. Check Find Next and single Replace too. Unlike [a partial label replacement](replace-price.md), this selects the wrong cell **before any edit**. Both cells are inside the selection, unlike [Replace on blanks](replace-blanks.md). No matching report found in the trackers or earlier reviews.
