# Sorting can move a box that spans two rows

**Open · 2026-12-29 · DNA Calc `8016095dca9fe453cd4879b6bb561fa5f591d0e1`**

Two workbooks show the same rectangle over the same two rows. Both say to move it with cells without resizing it. Sort the rows and one box moves down a row, partly outside the sorted range. The other stays. Saving and reopening keeps the difference.

## Two numbers and one rectangle

The [case](cases/shape-sort.rs) uses the workbook host and its XLSX writer. In each new workbook enter 2 in A1 and 1 in A2. Place an 8 by 20 point rectangle 2 points from the top and left of A1. Save it once using two corners and `editAs="oneCell"`, and in the other workbook using the starting corner and the size. Reopen before sorting A1:A2 ascending without a header. Both sorts put 1 above 2. Only the drawing differs.

Run from the root on Linux with Rust 1.94.1. For a clean checkout of the tested commit set `case_rs` to the absolute path of the case from the review branch.

```sh
case_rs="$PWD/docs/reviews/codex/cases/shape-sort.rs"
out=$(mktemp -d)
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-host
rustc --edition 2024 -L dependency="$out/debug/deps" --extern calc_host="$out/debug/libcalc_host.rlib" \
    "$case_rs" -o "$out/shape-sort"
"$out/shape-sort"
```

Top edge in points on a clean build of master, default settings. The last assertion fails for the 20 point box.

| Height and storage | Before | Sort | Undo | Redo | Reopen |
|---|---:|---:|---:|---:|---:|
| 8, two corners | 2 | 17 | 2 | 17 | 17 |
| 8, corner and size | 2 | 17 | 2 | 17 | 17 |
| 20, two corners | 2 | 2 | 2 | 2 | 2 |
| 20, corner and size | 2 | 17 | 2 | 17 | 17 |

## Why the two versions should agree

DNA Calc treats both encodings as `Placement = 2` in [drawing_facts.rs:1588–1605](../../../crates/calc-host/src/automation/drawing_facts.rs#L1588-L1605). It uses the size to find the [bottom right cell](../../../crates/calc-host/src/automation/drawing_facts.rs#L1493-L1513). The stated [sort rule](../../../crates/calc-host/src/shift.rs#L571-L575) moves an object within one row and leaves a larger one in place. Both tall boxes span rows 1 and 2, so both should stay at 2 points. The Excel [recording](../../../crates/calc-host-vba/tests/fixtures/real-macros-19/excel.tsv#L10-L19) covers a small shape only. This report tests DNA Calc's own rule, without claiming an Excel result for either tall box.

Separately tested `Range.Sort` on three rows, then on the transposed columns, with automatic and manual calculation. Before sorting, both large objects reported placement 2, equal rectangles and the same corner cells (C2:D3 for rows, B3:C4 for columns). Only the corner-and-size version moved from line 2 to line 4. The small pair moved together. Borders and validation stayed, notes followed their records and a formula outside the sort changed from 10266 to 3302 after calculation in both layouts.

**Hypothesis:** [sorted_objects](../../../crates/calc-host/src/shift.rs#L578-L596) decides whether to move a shape using [anchor_area](../../../crates/calc-host/src/shift.rs#L713-L719). For a one-cell anchor the latter counts the starting cell alone, regardless of width and height. Charts share the decision and deserve the same check. The tracker (dc-3zb90) records the intended rule and a different known formula issue. No matching report found in either tracker or prior review.
