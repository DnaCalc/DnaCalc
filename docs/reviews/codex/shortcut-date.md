# COUNT skips the date entered by Ctrl+;

**Classic puts text in the date column under Croatian, Hungarian and Korean regional settings.** A count of dates misses the observation. Save, reopen and recalculate and the count still says zero. Changing only punctuation and spacing lets the same workbook count the date.

## One observation on February 29

1. Start a blank worksheet with the standard Croatian profile. The case sets the workbook clock to February 29, 2028. In B1 type `29.02.2028`. Put `=COUNT(A1)` in A2 and `=COUNT(B1)` in B2.
2. In General cell A1, use `Ctrl+;` and press Enter. Both formulas should now give 1 because [the shortcut inserts a date serial](../../design/front-end/book/appendix-a-classic-gestures.md#L31).
3. Undo and redo the shortcut entry, then save as XLSX, reopen and rebuild. Repeat with the other profiles below.

| Profile | Shortcut in A1 | Typed in B1 | A2 | B2 |
|---|---|---|---:|---:|
| Croatian | `29.02.2028.` | `29.02.2028` | **0** | 1 |
| Hungarian | `2028. 02. 29.` | `2028. 02. 29` | **0** | 1 |
| Korean | `2028. 2. 29.` | `2028/2/29` | **0** | 1 |
| German | `29.02.2028` | `29.02.2028` | 1 | 1 |

In the full-year check below, all three affected profiles saved the shortcut entry as a shared string. Each typed February 29 saved as the number 46812 with date format 14. The same distinction held on ordinary days.

## The command returns display text without checking it

[Classic](../../../apps/dna-calc-desktop/src/carrier.rs#L16-L27) supplies the region. The [grid](../../../apps/dna-grid/src/lib.rs#L777-L781) asks [the workbook](../../../crates/calc-skin-host/src/query.rs#L2127-L2131) for the date and [types the answer](../../../apps/dna-kit/src/session.rs#L1828-L1848). The [date branch](../../../crates/calc-host/src/search.rs#L278-L286) returns the [regional short date](../../../crates/calc-func/src/locale.rs#L596-L626) without checking that a General cell will take it as a date. [Entry keeps unrecognized text](../../../crates/calc-formula-kernel/src/entry.rs#L159-L172).

The [date reader](../../../crates/calc-func/src/value_text.rs#L803-L819) accepts a point between fields in regions with a point as their date separator. The last point has no following field. Removing it alone restored the Croatian and Hungarian dates. In the [Korean profile](../../../crates/calc-func/src/locale.rs#L1336-L1346) the date separator is `/` despite the points in the short date. Removing only the final point from `2028. 1. 1.` still failed. Using slashes worked. The [Finnish time shortcut](shortcut-time.md) takes another branch and accepts a number with the wrong meaning.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh shortcut_date target/date-review
```

The [case](cases/entry.rs#L3164-L3170) uses [the same fixed clock and workbook commands as the time case](cases/entry.rs#L3110-L3156). Only the final comparison fails. Clean isolated master `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`, Linux x86-64. The shortcut arrived in [818a79e4a](https://github.com/DnaCalc/DnaCalc/commit/818a79e4aaed8289983ee787ee513dea2cab15e5). No browser, physical key or live Excel run.

I tried all 366 dates in 2028 under each profile, twice with different hour padding. **All 2,196 shortcut dates in the three affected regions saved as text.** All 732 German shortcut dates and all 2,928 typed dates gave the right serial. Checked Undo, Redo, reopening, Calculate, and the cell types, date formats and 5,856 COUNT results in 96 files. Every file matched the earlier build `c41695146` part for part.
