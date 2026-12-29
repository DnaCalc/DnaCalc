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

## A new sparkline switches sheets too

On the same clean build, run the [sparkline case](cases/entry.rs#L750) with the default host settings:

```sh
bash docs/reviews/codex/cases/entry.sh sparkline_reused_tab
```

Add Sales and Spare to a blank workbook. Put 30, 20, 11 in Sales!A2:C2 and 10, 40, 80 in Spare!A2:C2. On Sheet1 put `=SUM(Sales!A2:C2)` beside a sparkline for that range. Rename Sales to Archive, then Spare to Sales. No cells move.

The total stays 61. The grid receives **no amount** after the first rename, then **10, 40, 80** after the second. Undoing both restores 30, 20, 11. Redoing both and reopening the XLSX brings back the wrong series. If the sparkline is saved and reopened before renaming, the host refuses the rename and leaves sales intact, as in the [existing test for a file-held sparkline](../../../crates/calc-host/tests/round_trip.rs#L34826-L34832) and dc-e5t02.7. An accepted rename should keep the original amounts.

The same switch occurred with the amounts down B2:B4. The saved worksheet says `SUM(Archive!B2:B4)` beside a sparkline still reading `Sales!B2:B4`. Editing the middle sale to 17 then gives 58 beside an unchanged 10, 40, 80. The sparkline switched even when the source sheets existed at open. A column chart kept the sales, series name and months.

## Where to look

The [rename guard](../../../crates/calc-host/src/command.rs#L1947-L1971) checks [the loaded package](../../../crates/calc-doc/src/load/mod.rs#L1080-L1091). The [model rewrite](../../../crates/calc-doc-model/src/structural.rs#L922-L952) handles charts, shape text and tables. **Hypothesis:** a control or sparkline created since opening the file misses both checks, so [choosing an item](../../../crates/calc-host/src/sparklines.rs#L397-L413) writes through the old spelling and [reading a series](../../../crates/calc-host/src/sparklines.rs#L226-L246) uses it too.

No row or column moved and the link uses no defined name, unlike [a row insertion](drop-link.md) and [a name containing a digit](drop-name.md). The open dc-7hqis concerns dialog sheets. I found no prior report of an accepted rename redirecting a new worksheet control.
