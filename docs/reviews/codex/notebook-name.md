# A Notebook edit takes over a name reused for another amount

**Open · 2026-12-29 · DNA Calc**

A workbook name that now means 99 silently becomes a reference to a Notebook array. A formula on another worksheet reads 3 instead of 99. The formula that used to read the Notebook result reads 0. Saving as XLSX and reopening keeps both changes.

## Reproduce

From the repository root with Bash, jq and the project toolchain, run the [case](cases/notebook.rs#L100):

```sh
bash docs/reviews/codex/cases/notebook.sh reused_name
```

1. In a new workbook, add `Retail = 7*6` in Notebook. Leave its worksheet hidden.
2. In Classic, open Name Manager with Ctrl+F3. Rename the workbook name Retail to RetailNew. Create a new workbook name Retail referring to `=99`.
3. On the original worksheet, enter `=SUM(Retail)` and `=SUM(RetailNew)` in A1 and B1. They give 99 and 42.
4. In Notebook, use Enter to edit the same result. Type `=SEQUENCE(2)` and press Ctrl+Enter. Read the two sums, Undo, Redo, save and reopen. Try `=7*8` instead in a fresh copy.

| Formula entered | After edit | Undo | Redo and XLSX reopen |
|---|---|---|---|
| `=7*8` | 99, 56 | 99, 42 | 99, 56 |
| `=SEQUENCE(2)` | 3, 0 | 99, 42 | 3, 0 |

**The new Retail must stay 99.** The [Notebook design](../../design/front-end/book/06-notebook.md#L95-L101) says the name of the result follows it when it moves. That name is now RetailNew, as the scalar control shows. If accepted, the two sums should therefore give 99 and 3. If the binding cannot be identified, refusing the edit would preserve the workbook. In a separate run with no replacement Retail, DNA Calc did refuse the resize: “The defined name is unavailable”. Both worksheet formulas retain their original text on reopen.

## Which name moves

`apps/dna-kit/src/name_manager.rs:173–210` sends the rename and definition as separate workbook changes. `apps/dna-view-notebook/src/commands.rs:1101–1119,1141–1148` takes a different path when the result moves. It supplies the Notebook item's stored output name to `author.rs:502–509`, which sets the formula of that name to the new spill reference. The behaviour suggests the item still holds the old spelling. Check referencing a result by clicking it (`commands.rs:1160–1167`) after an external rename too. This case needs no insertion or adjacent worksheet data, unlike the [neighbouring formula loss](notebook-column.md).

Verified on a fresh isolated build of `588c3093ff7ac2e9d9e432896da5049fc68d2192`, reviewing `8e8a731e7`. Linux x86-64, Rust 1.94.1, default automatic calculation, no randomness. The [runner](cases/notebook.sh) uses the shell's native page and actual Name Manager and Notebook commands, without browser automation. The existing naming test (`apps/dna-shell/tests/session.rs:3681–3776`) renames from inside the Notebook. No matching tracker report, review or engine fixture found.
