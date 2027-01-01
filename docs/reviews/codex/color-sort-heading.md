# Sort by Color moves the heading into the data

**A color offered by the filter arrow can move a record into the heading.** A list with one owl then counts none. Saving and reopening keeps the changed heading, the misplaced record and the zero. Undo restores the list.

## Three cells show the problem

1. Enter `Bird`, `Wren`, `Owl` down A1:A3. Give A3 a pink fill (`#FFC7CE`). Leave the heading in plain text. Put `=COUNTIF(A2:A3,"Owl")` in C1. It gives 1.
2. Select **A1:A2** and turn on Filter. The arrow in A1 offers the pink from A3. Choose **Sort by Color**, then pink.
3. Compare with starting from the same cells and selecting **A1:A3** instead. Both menus supply A3 for pink.

| Filter selection | A1, where the arrow stays | A2 | A3 | C1 |
|---|---|---|---|---:|
| A1:A2 | **Owl** | Bird | Wren | **0** |
| A1:A3 | Bird | Owl | Wren | 1 |

The arrow identifies A1 as the heading. Sorting the sightings should leave it there. The formula still counts the right range. The sort moved the only owl out of it. Selecting the whole list first avoids the problem.

## The sort loses track of which arrow supplied the color

The [menu](../../../crates/calc-host/src/filter/menu.rs#L64-L78) includes colors in the [rows directly below](../../../crates/calc-host/src/filter.rs#L36-L49) the filter. An ordinary [sort from the arrow](../../../apps/dna-grid/src/filter_menu.rs#L243-L259) uses the filter range. For a [color choice](../../../apps/dna-grid/src/filter_menu.rs#L674-L677), the grid sends [only the sample cell](../../../apps/dna-grid/src/filter_menu.rs#L262-L270). The [workbook port](../../../crates/calc-skin-host/src/batch.rs#L3172-L3197) passes that one cell to `prepare_sort_on_top`.

When A3 lies [outside the stored range](../../../crates/calc-host/src/actions.rs#L2788-L2796), the command treats it as a standalone selection. It finds the surrounding block and [guesses whether the first row is a heading](../../../crates/calc-host/src/actions.rs#L2818-L2838). Plain text over text fails that test. The block can also include columns beside the filter. The filter [remembers a sort only over its own data](../../../crates/calc-host/src/actions.rs#L3388-L3398), so this sort leaves no key for Reapply.

This differs from [Filter by Color](filter-extra-color.md), which refuses the same sample without moving anything. It also happens before the [saved color key](../findings.tsv#L299) comes into play. A fix needs to distinguish a choice from a particular arrow from a sort started on a standalone cell.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh color_sort_heading target/color-heading-review
```

The [case](cases/entry.rs#L2549-L2596) reads the menu, submits the command the grid builds, checks Undo, Redo and a full recalculation after reopening, then fails on the comparison above. I ran it on clean isolated master `c973b72f84980c749c6cda6a4290325cc3eb10df`, Linux x86-64, Automatic. I checked the grid in source. I did not run the browser or Excel. This is a heading moving inside DNA Calc, not a claim about which extra rows Excel sorts.

In 160 further sorts of three sightings, 32 took their fill or font color from below the original filter. All 16 with text alone moved the heading and saved zero. All 16 with an adjacent column also reordered that column, even in the eight where a numeric site ID kept the heading in place. These groups overlap. All 32 lost the sort key. The other 128 sorts kept their headings, neighbors and keys. They included tables, full selections, samples inside a shorter selection and lists extended by choosing a value and clearing the filter first. I checked the rows, formulas, answers and sort settings directly in 416 XLSX files.
