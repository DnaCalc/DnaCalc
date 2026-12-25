# PivotTables of many layouts in Excel's built-in styles (dc-j9amg)

Made by Excel 16.0.20625.20232 on 24 December 2026, language 1033, through its object model, over the 24 records on `Src`.

- `pivot-styles.xlsx`: one PivotTable on each sheet, in the order of the layouts in `cells.tsv`.
- `cells.tsv`: what `DisplayFormat` gave each of their 7,224 cells in six styles. First the 342 different looks, each with
  a number, then a line for each layout and style: per row its number, its first column and the look of each cell.
- `colors.tsv`: the color Excel gives each theme color and tint that the 84 built-in styles use, in the Office theme.

`crates/calc-doc/data/pivot-styles.tsv` holds the styles themselves, read in the same run. `tests/pivot_styles.rs` compares.
