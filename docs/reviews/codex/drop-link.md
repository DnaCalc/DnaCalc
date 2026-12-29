# Choosing Paid after a row insertion overwrites a formula

**Open · 2026-12-29 · DNA Calc**

The drop-down still writes to the old address. Choosing Paid replaces a formula with 2 and changes a total from **70 to 4**. After reopening, the control points to the right cell but the formula is gone and the total remains 4.

## Reproduce

1. On Data put `=30+5` in C4, 1 in C5 and `=C4*2` in D6. Add a Forms drop-down with New and Paid. Set `LinkedCell` to `C5`.
2. Insert row 1. The amount, selection and total now occupy C5, C6 and D7.
3. Select Paid (`Value = 2`), read the cells, save a copy as XLSM and reopen. Repeat from scratch, reopening a copy once between steps 2 and 3.

| When Paid is selected | Link | C6 | C5 formula or value | D7 |
|---|---|---:|---|---:|
| Immediately after inserting | C5 | 1 | **2** | **4** |
| Same result reopened | C6 | 1 | **2** | **4** |
| After reopening the inserted sheet | C6 | 2 | `=30+5` | 70 |
| That result reopened | C6 | 2 | `=30+5` | 70 |

**Expected:** both sequences should write 2 to C6 and leave the calculation alone. The [existing tests for dc-zjsg.8](../../../crates/calc-host/tests/report_objects.rs#L1894-L1932) require a linked cell to follow its row both live and on save. They use fixed addresses. Here the saved link itself identifies C6, and only the timing of the save changes which cell gets the number.

## Run the case

From the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh drop-link
```

The [paired cases](cases/drop-link.txt) failed on clean isolated master `487f6c21b10b0bd94f058cc0533047cc2b9bef87`, Linux x86-64, Rust 1.94.1, en-US, default calculation, in-memory workbook, no random inputs. Both interpreter and JIT requests gave the table above. No Excel run.

In a further 36 combinations per backend, 18 lost the formula. On Data and the original Results sheet, `C5` and `$C5` failed unless reopened between inserting and choosing. `C$5` and `$C$5` worked throughout. With a newly added Units sheet, even `Units!$C$5` failed unless the workbook was saved and reopened **before** inserting. Check that case alongside [sparkline sources on new sheets](sparkline-sales.md). The [earlier linked name case](drop-name.md) requires a name and creates the link after inserting. This case uses one sheet, no names and a link set before inserting.

## Where to look

[Setting the value](../../../crates/calc-host/src/automation/drawing_facts.rs#L2521-L2562) uses the [displayed link](../../../crates/calc-host/src/sparklines.rs#L506-L521) to [write the item number](../../../crates/calc-host/src/sparklines.rs#L397-L413). **Hypothesis:** the [live reference](../../../crates/calc-host/src/sparklines.rs#L28-L34) goes through [the name rewriter on the loaded workbook](../../../crates/calc-host/src/chart.rs#L1618-L1642), whereas [saving](../../../crates/calc-doc/src/save/structural.rs#L2405-L2425) rewrites a relative formula with a cell anchor. Check `ListFillRange` and column insertions on the same paths.
