# Ctrl-drag leaves a hole where Copy Cells puts 29

**Copying two counts with the fill handle can save a total of 11 instead of 40.** If a formula outside the selection supplies the 29, Ctrl-drag clears the receiving cell. Right-dragging the same handle and choosing **Copy Cells** puts 29 there. Undo restores the previous count. Redo loses it again.

## Two counts in one column

1. In a blank sheet enter `=SEQUENCE(1,2,11,18)` in A1. It also puts 29 in B1. Enter `11` in B2, `97` in B3 and `=SUM(B3:B4)` in D1. Leave B4 empty.
2. Select B1:B2, leaving A1 outside. Hold Ctrl and drag the fill handle down through B4. Read B3, B4 and D1. Undo, redo, save as XLSX and reopen.
3. Start again and right-drag to the same place, choosing **Copy Cells**. Repeat both ways on a blank sheet with 29 typed in B1 instead of the formula in A1.

| Source of B1 | Copy Cells: B3, B4, total | Ctrl-drag: B3, B4, total |
|---|---|---|
| Typed 29 | 29, 11, 40 | 29, 11, 40 |
| Result from A1 | 29, 11, 40 | **empty, 11, 11** |

All four results survived reopening with a rebuild. Both commands should repeat the two counts. [Classic's fill handle](../../../docs/design/front-end/book/appendix-a-classic-gestures.md#L87-L90) switches to copy with Ctrl for a pair of numbers. [The workbook test](../../../crates/calc-skin-host/tests/workbook.rs#L6648-L6679) checks that distinction. This is a comparison of two DNA Calc commands. It makes no claim about Excel's handling of this mixed selection.

## A cell without its own input can still contain a result

[Classic](../../../apps/dna-grid/src/fill_handle.rs#L235-L255) sends the [Ctrl flag or the menu choice](../../../apps/dna-grid/src/fill_handle.rs#L448-L478) to [the same workbook port](../../../crates/calc-skin-host/src/batch.rs#L1810-L1832). [Copy Cells bypasses the series code](../../../crates/calc-host/src/paste.rs#L840-L887). A fill [takes the value](../../../crates/calc-host/src/copy.rs#L2564-L2580) of a spill cell whose formula lies outside the selection. This is distinct from pasting with the clipboard, where leaving such a cell empty is deliberate (`dc-qst8n`).

The [repair for a number and a blank](https://github.com/DnaCalc/DnaCalc/commit/79ea7617f0d1878da52b00311be1ad04d6185886) extended the [gap check](../../../crates/calc-host/src/copy.rs#L2309-L2328) to two-cell selections with one input. Only B2 has its own input. That check clears B3 and goes on to B4 before it reaches [the Ctrl rule](../../../crates/calc-host/src/copy.rs#L2380-L2388). When both counts come from neighboring formulas neither has an input, so the gap check does nothing and both counts arrive. With `=11` in B2, ordinary drag and Fill Without Formatting also lost 29 on `1e86c0349`.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh fill_spilled_count target/fill-spilled-count
```

The [case](cases/entry.rs#L2961-L3009) passed on the repair's parent `e1bc5019f`. Only the last comparison failed on clean isolated `1e86c0349` and `e43000ac968d695622a168a3d4e59cb5481ccbc3`. Linux x86-64, Automatic, Classic's workbook port. No browser or live Excel run.

In **320 trials per build**, the parent lost no values. Each newer build lost 112 copies of 29 in 64 trials. All 64 used Ctrl with a spill result beside an entered number or formula. The 160 menu choices and 96 other Ctrl trials agreed, including two spill results, two typed counts and a genuine blank. Tested all four directions, either order, two or five receiving cells, reopening before filling, Undo, Redo and changing the original result to 53 after reopening. In the saved pairs only the worksheet differed. The dropped cells accounted for the entire difference in each sum.

Separately, 160 fills per newer build kept the actual gaps and continued the number, numbered label, custom list and date. Checked the values and formats of all 4,480 destination cells per build, including formatted blanks and Fill Without Formatting. The [recorded example](../findings.tsv#L395) of 17 and an empty cell still continues with 18, an empty cell and 19.
