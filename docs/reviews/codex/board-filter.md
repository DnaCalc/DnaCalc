# Selecting code 007 on the Board shows the row for 7

**Open · 2026-12-29 · DNA Calc**

The Columns overview counts two tasks with the text code `007`. Choose that value and the Board shows just the task with the numeric code `7`. If no task has that number, neither of the matching tasks shows up. Clearing the filter brings back all three. No cell was changed.

## Reproduce

Enter this plain list in A1:C4. The apostrophe keeps `007` as text.

| Task | Status | Code |
|---|---|---|
| Car | Open | `'007` |
| Van | Done | `7` |
| Box | Done | `'007` |

Open Board, choose **Columns** and select `007` under Code. The [user guide](../../user/README.md#L68-L72) says this leaves only the rows of that value. The overview itself distinguishes 007 from 7. The [existing lane test](../../../apps/dna-view-board/src/model.rs#L621) explicitly requires `007` to stay text.

Run this [case](cases/board.rs) from the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/board.sh filter
```

| Code for Car and Box | Van | Overview count for Car's code | Rows after selection |
|---|---|---:|---|
| AA | 7 | 2 | Car, Box |
| 7 as a number | 8 | 2 | Car, Box |
| 007 as text | 8 | 2 | None |
| 007 as text | 7 | 2 | Van |

The same loss occurred with text `7` and `TRUE` in a separate check. Accented text, a comma and an embedded apostrophe worked. Grouping by the text code directly, without the overview filter, kept the right row identities.

## Where the type is lost

`apps/dna-view-board/src/model.rs:437–453` joins each value to its count as text. Both the displayed label and the filter entry come back as `007`. `overview.rs:44–52` passes this entry to `Only`. `model.rs:376–393` then builds a numeric comparison. The ordinary lane reader at `model.rs:415–431` keeps a text marker for the same input. Also check values containing a line break: the overview uses one to separate its results.

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no random inputs. Reviewed `6408338f9`. The case uses the native workbook service and the Board's own overview formula and reader. It applies the selection the button passes and checks the resulting card rows, without driving a browser. No matching tracker entry, report or engine fixture found.
