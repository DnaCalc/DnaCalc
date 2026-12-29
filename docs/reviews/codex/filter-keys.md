# A quick filter search can sort the sales and overwrite the heading

**Open · 2026-12-29 · DNA Calc Classic**

Searching for `s` under Region should show just West, with a subtotal of 12. The same keys can instead **sort both rows, overwrite Region with `e` and leave the subtotal at 29**. One Undo brings the heading back but leaves the rows sorted. A second Undo restores their order.

## Reproduce

1. Put Region and Sales in A1:B1, West and 12 in A2:B2 and North and 17 in A3:B3. Put `=SUBTOTAL(109,B2:B3)` in D1. It gives 29.
2. Select A1 and turn on filters with Ctrl+Shift+L. Press Alt+Down, then `e` for Search, then `s`. When the text field appears, press Enter.
3. Compare waiting for the menu before `e` and for Search before `s` with sending those first three keys together. Return to the original state between trials.

| After Enter | First heading | Visible rows in order | D1 |
|---|---|---|---:|
| Wait for each field | Region | West 12 | 12 |
| Quick, when the fault occurs | **e** | North 17, West 12 | **29** |
| Undo once | Region | North 17, West 12 | 29 |
| Undo twice | Region | West 12, North 17 | 29 |
| Redo twice | **e** | North 17, West 12 | **29** |

Use the [Classic build instructions](second-selection.md#run-on-a-clean-build) and set `url` to the served page. Run the [keyboard case](cases/filter-keys.sh) from the repository root:

```sh
bash docs/reviews/codex/cases/filter-keys.sh "$url"
```

The script uses browser keys and observes focus, clicks, visible rows and the formula result. It tries up to 32 quick searches after the paced one and fails after verifying both Undos and Redos. Timing varies. A run without this ordering does not rule it out.

On clean isolated DNA Calc `0f184a1ae0b19e06d6cd38d6b8bce7cacf769313` the first quick trial failed. On `0354694cb47f90a30077b521e7c3ef08512fc721` two fresh sessions failed on trials 9 and 16. Linux x86-64, Chromium, agent-browser 0.38.1, 1490 × 930 at 2×, blank workbook and default calculation. No random inputs or Excel run.

## The later letter reached the menu first

On `0f184a1ae`, relative to Alt+Down, the grid received `e` at 62.1 ms, the menu got focus at 70.0 ms and received `s` at 83.5 ms. At 83.9 ms the page clicked Sort Ascending. At 462.6 ms the cell editor got focus. Enter reached that editor with `e` in it. All four key presses were trusted browser events. The script never clicked Sort.

**Expected:** [keys typed before the menu opens belong to the list](../../../apps/dna-grid/src/column_entries.rs#L243-L247). [E goes to Search](../../../apps/dna-grid/src/filter_list.rs#L343-L351). Only West contains `s`. The [existing browser case](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L27993-L28007) requires the same ordering with `ecb`. The menu uses [S for sort](../../../apps/dna-grid/src/filter_menu.rs#L567-L572) outside the search field.

**Hypothesis:** the [menu handler](../../../apps/dna-grid/src/filter_menu.rs#L472-L543) can act on a later key while the earlier one is still waiting for [focus and replay](../../../apps/dna-kit/src/session.rs#L483-L523). Check the [guard added for quick keys](../../../apps/dna-kit/src/session.rs#L3429-L3434) in `83e1135cd` and whether it runs before the menu handles the letter. I found the earlier search-order repair, but no open report of this remaining sort and heading edit. Check `o` for descending sort and `c` for clearing an existing filter too.
