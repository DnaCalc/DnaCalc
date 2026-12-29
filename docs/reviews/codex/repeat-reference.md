# Confirming a whole column again leaves just one sale

**Open · 2026-12-29 · DNA Calc**

A C add-in asks which cells to total. The person chooses column C. If the add-in offers the last answer again and the person presses OK without editing it, **the sum changes from 182 to 7**. Asking for rows 2 and 3 instead changes 182 to zero.

## Reproduce

Run from the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/entry.sh repeat_reference
```

The [case](cases/entry.rs#L680) uses a fresh workbook for each selection. Put 175 in C2 and 7 in C3. Show a `DIALOG.BOX` table with a reference field (item type 10) and an OK button. Enter the selection and accept. Give the returned table directly to the same dialog and accept immediately. Only then write `=SUM(...)` with the two returned addresses through `Range.FormulaR1C1` in A8 and A9. Check the calculated numbers by bits.

| Selection | First answer | Second answer | A8 | A9 |
|---|---|---|---:|---:|
| `$C$2:$C$3` | `R2C3:R3C3` | `R2C3:R3C3` | 182 | 182 |
| `$C$1:$C$1048576` | `R1C3:R1048576C3` | `R1C3:R1048576C3` | 182 | 182 |
| `$C:$C` | `C3` | `R3C3` | 182 | 7 |
| `Sheet1!$C:$C` | `Sheet1!C3` | `Sheet1!R3C3` | 182 | 7 |
| `$2:$3` | `R2:R3` | `R2C18:R3C18` | 182 | 0 |

All five selections contain both amounts and no others. Confirming the previous answer should leave those same cells selected. The two full-column spellings cover exactly the same cells. The field for a **formula** (item type 9) also kept `=SUM(C3)` and displayed `=SUM($C:$C)` on reopening in a separate check. No Excel comparison is needed to show the change in meaning.

## Where to look

The [dialog contract](../../../crates/calc-host/src/c_api_dialog.rs#L37-L42) puts A1 addresses on screen and R1C1 addresses in the table. `C3` in that table means column 3. On reopening, [the reference field](../../../crates/calc-host/src/c_api_dialog.rs#L236-L240) skips conversion when [the text also looks like an A1 address](../../../crates/calc-xll-values/src/nowhere.rs#L41-L60). The second form sent to the screen contains `C3` rather than `$C:$C`. [Accepting](../../../crates/calc-host/src/c_api_dialog.rs#L565-L569) converts that cell to `R3C3`. Likewise `R2:R3` becomes two cells in column R. Preserve the ordinary A1 and R1C1 inputs in the [existing tests](../../../crates/calc-host/src/c_api_dialog.rs#L639-L655) when checking the ambiguous ones. Check multiple columns too: `$B:$D` returned `C2:C4`, then `R2C3:R4C3`.

Tested on isolated clean master `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux x86-64, debug, default workbook settings, Guarded in-memory command. The test supplies the screen events to the [same host call](../../../crates/calc-host/src/c_api_macros.rs#L295-L317) the [page add-in uses](../../../crates/calc-xll-page/src/callbacks.rs#L467-L470). No external add-in or graphical window, no random inputs. Related work: dc-x-9e40c and dc-yovfx. No previous report of this repeat selection found.
