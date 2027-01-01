# The time shortcut enters November 1959 at 11:59

**With Finnish regional settings, the new time shortcut either enters a date or refuses to type.** A formula that converts the start time of a bird count into minutes after midnight gives 31,471,200 instead of 719. Reopening and rebuilding keeps the wrong number. Typing `11:59` with a colon works.

## One clock and two General cells

1. Use Classic with the standard `fi-FI` profile and a blank worksheet. The case fixes the workbook's wall clock at 11:59:30 on February 29, 2028.
2. In A1 use `Ctrl+Shift+:` and press Enter. In B1 type `11:59` and press Enter.
3. Compare `=A1*1440` with `=B1*1440`. Save as XLSX, reopen and recalculate.

| Region | Shortcut text | A2, live and reopened | B2, live and reopened |
|---|---|---:|---:|
| Swedish | `11:59` | 719 | 719 |
| Finnish | `11.59` | **31,471,200** | 719 |

The [grid contract](../../design/front-end/book/appendix-a-classic-gestures.md#L31) calls for a fixed serial number with a time format. [The command](../../../crates/calc-host/src/search.rs#L276-L294) drops seconds. At 11:59 the time must be 719 minutes into a 1,440-minute day. The Finnish shortcut saved **21855**, November 1, 1959 in the 1900 date system, with the month and year format (17). The typed time saved `0.49930555555555556` with the hour and minute format (20).

## The check accepts any number

[Classic](../../../apps/dna-calc-desktop/src/carrier.rs#L16-L27) opens the workbook with its regional profile. The [grid command](../../../apps/dna-grid/src/lib.rs#L1365-L1370) asks [the workbook](../../../crates/calc-skin-host/src/query.rs#L2127-L2131) for text, then [starts an ordinary entry](../../../apps/dna-kit/src/session.rs#L1828-L1848). The Finnish profile [uses a point for both separators](../../../crates/calc-func/src/locale.rs#L1021-L1028). Formatting [replaces the colon](../../../crates/calc-func/src/format/datetime.rs#L1432-L1435) with that point. The [reader](../../../crates/calc-func/src/value_text.rs#L805-L817) takes the point between numbers as a date separator. For `11.59` it [takes the second field as a year](../../../crates/calc-func/src/value_text.rs#L1102-L1133).

`now_text` [accepts the first candidate that reads as any number](../../../crates/calc-host/src/search.rs#L287-L293). It never compares that number to the minute it set out to type. When none reads, as at noon, the query refuses with “The region of this workbook has no form for it.” The [formula bar](../../../crates/calc-host/src/search.rs#L259-L273) also checks for any number, but uses other forms including seconds. This case concerns only the shortcut.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh shortcut_time target/time-review
```

The [case](cases/entry.rs#L3110-L3162) uses `NowTextOf` and `Enter` through Classic's workbook port. It checks Undo, Redo and reopening with a rebuild. Only the final Finnish comparison fails. Clean isolated builds of `c41695146` and `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`, Linux x86-64. The shortcut arrived in [818a79e4a](https://github.com/DnaCalc/DnaCalc/commit/818a79e4aaed8289983ee787ee513dea2cab15e5). No browser, physical key or live Excel run.

I tried every minute of the day with the leading hour zero on and off. **For each setting, 840 Finnish entries saved dates and 600 were refused. None saved a time.** The Swedish shortcut and typing a colon in either region gave the right time throughout. I checked the entries, formats and COUNT results in 96 files. Across the two Finnish runs, 552 entries saved a day and month and 1,128 saved a month and year. The 1,200 refusals left the corresponding cells empty.
