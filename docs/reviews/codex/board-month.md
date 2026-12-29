# A monthly Board total splits by time of day

**Open · 2026-12-29 · DNA Calc**

Two tasks in January have 11 hours between them. **Start, by month** gives two lanes both headed Jan 2026, one with 4 hours and one with 7. Neither shows the month's total. The dates and hours on the worksheet are unchanged.

## Reproduce

Enter this list in A1:C3 in an en-US workbook. On the Board choose **Start, by month** for Lanes and **Hours** for Total.

| Task | Start | Hours |
|---|---|---:|
| Car | 1/9/2026 12:00 | 4 |
| Van | 1/22/2026 18:00 | 7 |

Run the [native case](cases/board.rs) with Bash, jq and the project toolchain from the repository root:

```sh
bash docs/reviews/codex/cases/board.sh month
```

| Start dates in 2026 | Lanes: count and total |
|---|---|
| Jan 9 and Jan 22, no times | Jan: 2 tasks, 11 hours |
| Jan 9 and Jan 22, both noon | Jan: 2 tasks, 11 hours |
| Jan 9 noon and Feb 22 at 18:00 | Jan: 1 task, 4 hours. Feb: 1 task, 7 hours |
| Jan 9 noon and Jan 22 at 18:00 | Jan: 1 task, 4 hours. Jan: 1 task, 7 hours |

The [design](../../design/front-end/BOARD.md#where-it-starts) specifies lanes by month. The [user guide](../../user/README.md#L68-L72) specifies a total for each lane. Changing the time on January 22 cannot put the task in a different month.

## Where the times survive

`apps/dna-view-board/src/model.rs:340–349` subtracts the day of the month and adds one. That leaves the time on the first day. A separate three-row run returned grouping values `46023.5` and `46023.75`, each labelled `Jan 2026`. `model.rs:406–412` groups before applying the month label. `model.rs:518–540` matches rows against these distinct values and `lanes.rs:55–83` presents each count and total. Check **Across** with dates too: it takes the same grouping expression.

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no random inputs. Reviewed `6408338f9`. The [runner](cases/board.sh) checks the actual lane names, row counts and formatted totals provided to the view by the Board reader and workbook service. No browser run. No matching tracker entry, report or engine fixture found.
