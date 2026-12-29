# A copied checkbox moves from Paid to Due in the saved file

**Open · 2026-12-29 · DNA Calc**

After an insertion and a sheet copy, both checkboxes sit beside Paid. Reopen the workbook and the copy sits beside Due. The copied sheet still has all its rows. Only the control has gone back to its old row.

## Reproduce

Run the [worksheet macro](cases/copy-position.rs) with the [same save and reopen steps](cases/copied_control.rs) on two fresh workbooks. From DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh copy-position.rs
```

1. On Month put Due in C3 and Paid in C4. Give the rows a height of 15 points. Add a checkbox at A4 with `Placement = xlMove`. Save and reopen the XLSM.
2. Insert row 1 and copy Month after itself. On each sheet read the checkbox's `TopLeftCell` and the text in column C on that row.
3. Save and reopen. Read again. In the second run also reopen between inserting and copying.

| Reopen between edits? | Before final save, original / copy | After reopen, original / copy |
|---|---|---|
| No | A5 Paid / A5 Paid | A5 Paid / **A4 Due** |
| Yes | A5 Paid / A5 Paid | A5 Paid / A5 Paid |

**Expected:** both checkboxes should stay at A5 beside Paid. The control follows cells, the row moved once, both sheet copies agree at save time, and nothing has moved since. Before the save `TopLeftCell` agrees through `Shapes` and `OLEObjects`. After reopening, both report A4 for the copy. The original and copied sheets still have Due in C4 and Paid in C5.

The file itself confirms the mismatch. In the failing run the zero-based start row of `controlPr/anchor` is **4** in `xl/worksheets/sheet1.xml` but **3** in `xl/worksheets/dnaSheet1.xml`. Both have `moveWithCells="1"`. The two VML anchors also start on 4 and 3. In the control run all four anchors start on 4. Deleting row 1 instead left the copy one row too low. Inserting below the checkbox left both at A4.

Reproduced on clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, default host options, Guarded, synthetic worksheet project. No Excel run. Unlike the [linked address fault](copy-link.md), this needs no linked cell or second source sheet and **appears on reopening**. The [copy test](../../../crates/calc-host-vba/tests/opened_projects.rs#L6753-L6826) has no row insertion. I found no matching report under dc-m2mm5, dc-ruhws or in previous reviews.

## Where to look

The [copy](../../../crates/calc-host/src/sheet_copy.rs#L514-L520) prefers a separate control position over the shape's anchor. When [preparing a new control for save](../../../crates/calc-doc/src/save/mod.rs#L170-L188), the current shape supplies the name and placement flags. The [worksheet and VML writers](../../../crates/calc-doc/src/save/controls_new.rs#L19-L45) both use the control's anchor. A stale position taking precedence over the moved shape is a hypothesis. Check column edits and copying into another workbook too.
