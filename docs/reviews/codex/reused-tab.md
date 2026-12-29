# A new drop-down switches sheets when a tab name is reused

**Open · 2026-12-29 · DNA Calc**

Choosing Paid leaves the original selection at 1 and replaces **a formula on another sheet** with 2. A total falls from 50 to 10. Saving, reopening and rebuilding leave it at 10.

## Reproduce

Run the [paired cases](cases/reused-tab.txt) with Bash, Rust and jq from the DnaCalc root:

```sh
bash docs/reviews/codex/cases/macros.sh reused-tab
```

1. Use three worksheets in order: Data, Results, Spare. Put 1 in Results!C5, `=6*7` in Spare!C5 and `=Spare!C5+8` in Data!B1.
2. On Data add a Forms drop-down listing New and Paid. Set `LinkedCell` to `Results!$C$5`.
3. Rename Results to Archive and Spare to Results. Both renames succeed. Select Paid (`Value = 2`). Read the same three cells by worksheet identity. Save a copy as XLSM, open it, rebuild and check again by sheet position.

| When linked | Archive!C5 | Results!C5 | Data!B1 |
|---|---:|---|---:|
| Before the renames, live and reopened | **1** | **2** | **10** |
| After the renames, live and reopened | 2 | `=6*7` | 50 |

**Expected:** keep the link on the second sheet or refuse the rename. The [rename rule](../../../crates/calc-doc/src/load/sheet_names.rs#L1-L6) explicitly covers a control's linked cell. The case allows error 1004 on the first rename and checks the original cells even then. In separate runs reopening *before* renaming produced that refusal: a drawing or control on Data still named the sheet. A workbook name pointing to the same cell followed the rename correctly. Without reusing the tab name, the direct link stopped updating the original cell.

Both interpreter and JIT requests gave the table on clean isolated master `487f6c21b10b0bd94f058cc0533047cc2b9bef87`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, synthetic in-memory workbook. No random input or Excel run. In `payments.xlsm` the VML and control properties both still say `Results!$C$5`. The third worksheet's C5 has just `<v>2</v>`, no formula. Data!B1 now holds `Results!C5+8` and a cached 10.

## Where to look

The [rename guard](../../../crates/calc-host/src/command.rs#L1947-L1971) checks [the loaded package](../../../crates/calc-doc/src/load/mod.rs#L1080-L1091). The [model rewrite](../../../crates/calc-doc-model/src/structural.rs#L922-L952) handles charts, shape text and tables. **Hypothesis:** a control created since opening the file misses both checks, so [choosing an item](../../../crates/calc-host/src/sparklines.rs#L397-L413) writes through the old spelling. Check new list sources and sparklines at the same boundary.

No row or column moved and the link uses no defined name, unlike [a row insertion](drop-link.md) and [a name containing a digit](drop-name.md). The open dc-7hqis concerns dialog sheets. I found no prior report of an accepted rename redirecting a new worksheet control.
