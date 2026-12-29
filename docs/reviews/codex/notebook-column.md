# Editing a Notebook formula deletes the formula in an inserted column

**Open · 2026-12-29 · DNA Calc**

Changing one named result from a number to two rows clears an unrelated worksheet formula. Its total drops from 28 to 3. Undo restores the missing formula, but Redo removes it again and the loss survives saving and reopening the workbook.

## Reproduce

Run the [case](cases/notebook.rs) from the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/notebook.sh inserted_column
```

1. In a blank workbook, open Notebook and add `Quotes = 7*6`. Show the Notebook worksheet and switch to Classic. A2 says Quotes and B2 is 42.
2. Insert a column at B. A2 still says Quotes. The Notebook formula is now in C2. Enter `=17+8` in the new B2 and `=B2+3` in D2. Check 25 and 28.
3. In Notebook, open the same result with Enter, replace its formula with `=SEQUENCE(2)` and press Ctrl+Enter. The two values appear at A10:A11. Check B2 and D2, Undo, Redo, save as XLSX and reopen.

| Original and edit | B2 input after edit, Redo and reopen | D2 at those points |
|---|---|---:|
| Named, change to `=7*8` | `=17+8` | 28 |
| Unnamed `=7*6`, change to `=SEQUENCE(2)` | `=17+8` | 28 |
| Named, change to `=SEQUENCE(2)` | empty | 3 |

**B2 should still contain `=17+8` in all three cases.** The [Notebook design](../../design/front-end/book/06-notebook.md#L95-L101) moves the result when its size changes. B2 was inserted after the result was created. It is neither the original label at A2 nor part of the old or new result. The test checks the editor opens at C2. After reopening, A2 still says Quotes and D2 still contains `=B2+3`. Undo restores both the B2 formula and the original 42.

## The cell to the left is not necessarily the label

`apps/dna-view-notebook/src/author.rs:387–390` writes the label where placement specified. When a single result moves, `commands.rs:1136–1139` includes the cell immediately to its left in ClearContents if the result has a name. Here that clears B2:C2. Check naming an initially unnamed result with `notebook.name-output` too: `names.rs:51–80` defines a name without writing a label. In a separate check the same edit also erased a neighbour in that situation.

Verified on a clean isolated build of `588c3093ff7ac2e9d9e432896da5049fc68d2192` while reviewing `8e8a731e7`. The [runner](cases/notebook.sh) uses the native shell test page, Classic and Notebook commands, and the workbook service on Linux x86-64, Rust 1.94.1, default settings and automatic calculation. No browser automation, add-ins, macros or random inputs. All 19 existing Notebook session tests passed, including naming, obstruction and moving a lane (`apps/dna-shell/tests/session.rs:3681,3777,3871`). No matching tracker report, review or engine fixture found.
