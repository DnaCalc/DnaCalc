# Filter by Color refuses a color that the arrow offers

**A filter can select the next row by its number but refuses to select it by its fill.** Choosing the number once and clearing the filter makes the same color work. No cell or formatting change is needed.

## Two counts and one fill

1. Put `Birds` in A1, 11 in A2 and 29 in A3. Give A3 a pink fill (`#FFC7CE`). Put `=SUBTOTAL(109,A2:A3)` in C1. It gives 40.
2. Select **A1:A2** and turn on Filter. The Birds arrow offers 11 and 29, and under Filter by Color it offers pink and No Fill.
3. Choose pink. DNA Calc refuses: `AutoFilter needs a selected cell inside the filter's data rows (dc-971p); nothing changed`. The subtotal stays at 40.
4. Choose just 29 from the same arrow's list. C1 gives 29. Clear the filter without removing the arrow. C1 returns to 40. Choose pink again. This time C1 gives **29**.

Only A3 is pink. Both choices identify that one count. Including A3 in the original selection also makes pink work on the first attempt.

## The menu and the command use different ranges

[The menu](../../../crates/calc-host/src/filter/menu.rs#L64-L94) looks through the rows [immediately below the selection](../../../crates/calc-host/src/filter.rs#L38-L49). The [workbook port](../../../crates/calc-skin-host/src/column_filter.rs#L9-L49) returns the first cell of each color and icon. For pink it supplies A3. [The grid](../../../apps/dna-grid/src/filter_menu.rs#L656-L697) passes that address to [FilterByCell](../../../crates/calc-skin-host/src/batch.rs#L2458-L2485).

[The command](../../../crates/calc-host/src/filter.rs#L189-L205) checks A3 against A1:A2 before the [range can grow](../../../crates/calc-host/src/filter.rs#L763-L774). [Fill and font](../../../crates/calc-host/src/filter.rs#L618-L628) have another check against the supplied area. Choosing 29 instead sends the [header and a value](../../../apps/dna-grid/src/filter_menu.rs#L218-L231). This extends the range to A1:A3. Clear removes the criterion but leaves the longer range, so A3 now passes the check.

The [earlier menu repair](../findings.tsv#L290) makes the extra row available. Its [test](../../../crates/calc-skin-host/tests/workbook.rs#L12504-L12527) selects by value. This refusal happens before saving anything and is separate from [losing the original selection on save](saved-filter-range.md).

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh filter_extra_color target/filter-color-review
```

The [case](cases/entry.rs#L2499-L2547) reads the actual menu choices, submits the pink sample returned by Classic's workbook port and checks the calculated subtotal. It reports both outcomes before failing on the first refusal. Tested on clean isolated master `935730e3e3d86f613a41786a778c5cf58b57b936`, Linux x86-64, Automatic. I checked how the grid sends the command in source. I did not run the browser or Excel.

With three counts, all 24 choices whose sample came from below the initial range were refused: eight fills, eight font colors and eight icons. These included No Fill, Automatic and No Icon. The other 168 choices worked, including picking a sample in the original range, choosing by value, starting with the full range and clearing a value filter first. I varied whether the last row came before or after enabling the filter and whether I reopened before choosing. I checked Undo and Redo for accepted changes and inspected the criteria, ranges, hidden rows and subtotals in 192 XLSX files. In 96 menu checks a blank separator or a table boundary correctly kept the extra sample out.
