# Reapply moves a new subtotal and changes 40 to 0

Add a total below a filtered, sorted list of bird counts. **Data > Reapply moves the total above the observations and changes the cells it adds up.** Saving and reopening keeps the zero. A second Reapply hides the total altogether.

## Three observations and a total

1. Enter `Site` and `Birds` in A5:B5. Below them enter Hill 11, Hill 29 and Pine 13. Leave the rows above the headings empty.
2. Turn on Filter for A5:B8. Choose Hill, then sort Birds largest to smallest. Rows 6 and 7 show 29 and 11. Row 8 is hidden.
3. Enter `Total` in A9 and `=SUBTOTAL(9,B6:B8)` in B9. It gives 40.
4. Select A5 and choose Reapply. Compare with choosing Hill again in the Site filter before Reapply.

| After Reapply | Filter range | Location of Total | Formula | Result |
|---|---|---|---|---:|
| Directly | A5:B9 | A6 | `=SUBTOTAL(9,B3:B5)` | **0** |
| Choose Hill again first | A5:B9 | A9 | `=SUBTOTAL(9,B6:B8)` | 40 |

Both routes leave just row 8 hidden. In the first, the formula reads two empty cells and the heading. The count 11 now occupies B9. Undo restores the total and Redo moves it again. The same difference appears when reopening between steps 3 and 4.

## Filtering and sorting use different boundaries

The [filter grows to include row 9](../../../crates/calc-host/src/filter.rs#L763-L774). It [recognizes the subtotal](../../../crates/calc-host/src/filter.rs#L1412-L1420) and leaves that row visible even though its label is not Hill. [Reapply passes the longer range](../../../crates/calc-host/src/filter.rs#L366-L374) to [the sort](../../../crates/calc-host/src/actions.rs#L2887-L2894). But [the check that keeps totals last](../../../crates/calc-host/src/actions.rs#L3076-L3083) reads the filter still on the sheet, which ends at row 8. Because B9 falls outside that range, the check skips the total. The sort treats 40 as the largest observation.

Choosing Hill first extends the range before sorting. In both cases the saved file names `A5:B9` for the filter, `A6:B9` for the sort and `B5:B9` for its descending key. Only the direct route writes the total into B6. The expected result follows from DNA Calc's own rule that the filter's sort leaves its total last. The earlier [totals-line-sorted repair](../findings.tsv#L303) covers an existing total. [Recorded Excel cases](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L105) cover taking in new rows. I did not run Excel on this combination.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh appended_subtotal target/added-total-review
```

The [case](cases/entry.rs#L2378-L2440) uses Classic's workbook port on clean isolated master `935730e3e3d86f613a41786a778c5cf58b57b936`, Linux x86-64, Automatic. No browser. The final assertion fails on both direct runs. It checks the range, hidden row, formula and calculated result through Undo, Redo and XLSX reopening with rebuild.

In 128 further trials I varied the timing, SUBTOTAL 9 or 109, the site selection, reopening and whether one more sighting preceded the new total. All 16 totals newly included by Reapply moved and gave zero. All 48 totals already inside the range stayed last, including when the range had room for them before entry. All 64 ordinary new counts sorted correctly. I checked the ranges, hidden Pine row, formulas and counts in 192 saved files. A second Reapply after reopening hid all 16 moved totals.
