# Alt+Q reads a table heading as a function

**Select a formula that calls only AVERAGE and Alt+Q offers MAX instead.** The text `Max(cm)` is the heading of a column. Renaming it `Height(cm)` removes the function link altogether. The worksheet still calculates 40. **Type `AVERAGE` in the box** to find the right Handbook page.

## Change only the heading

1. Put `Height` in A1 and 11 in A2. Make A1:A2 a table called `Birds`, with headers.
2. Enter `=Birds[Height]+AVERAGE(23,35)` in C1 and `=Birds[Height]+29` in C2. Select each cell in turn and open Alt+Q without typing. The [selected cell's help](../../user/README.md#L154-L156) offers AVERAGE for C1 and no function for C2.
3. Change A1 to `Max(cm)`. Select C1 again. The Formula Bar reads `=Birds[Max(cm)]+AVERAGE(23,35)`. The box says **Selected: C1, a formula with MAX**. It offers the MAX page for C2 too, although C2 calls no function.

| A1 | C1 suggestion | C2 suggestion |
|---|---|---|
| `Height` | AVERAGE | None |
| `Max(cm)` | **MAX** | **MAX** |
| `Height(cm)` | **None** | None |
| `Max (cm)` | AVERAGE | None |

The worksheet's expression trace reads `Birds[Max(cm)]` as 11 and `AVERAGE(23,35)` as 29. Exchanging the two terms puts the real call first and restores the correct help. Undoing the rename also restores it. Redo and reopening bring back the wrong link.

## The search stops at the first opening parenthesis after a word

Reading [the search code](../../../apps/dna-shell/src/workbook/find_box.rs#L59-L76) suggested this test. It skips quotes but reads words inside square brackets. It returns `Max` or `Height` without reaching `AVERAGE`. [The selected-cell list](../../../apps/dna-shell/src/workbook/find_box.rs#L84-L96) looks up that one word. When it finds no Handbook entry it stops. [Typing a function](../../../apps/dna-shell/src/workbook/find_box.rs#L144-L145) searches the catalogue separately. The [existing test](../../../apps/dna-shell/src/workbook/find_box.rs#L326-L334) covers quoted strings and sheet names. Compare [formula assistance](../../../crates/calc-fml/src/assist.rs#L1023-L1042), which identifies calls in the syntax tree.

I checked eight formulas with nine replacement headings at entry, rename, Undo, Redo, reopening and restoring the original heading. **All 432 calculated values were 40.** Of 108 incorrect suggestions, 60 pointed to a different function, 12 offered a function for arithmetic alone and 36 omitted the real function. The 108 split evenly between rename, Redo and reopening. This is a DNA Calc help issue. It needs no prediction about Excel.

## Run the case

```sh
bash docs/reviews/codex/cases/heading-help.sh target/heading-check
```

The [case](cases/heading-help.sh) adds one native test to a build-directory copy of the shell. It uses the real worksheet, selected entry and [list behind the empty box](../../../apps/dna-shell/src/workbook/find_box.rs#L190-L199). It compares the link destinations without opening a browser. On isolated Linux master `fd02ae29d7ff9a047a5cc479c9a180036161cdcb`, only the last comparison failed, with the three differences in the table. All four typed searches found AVERAGE. I did not press physical keys or test a Windows window.
