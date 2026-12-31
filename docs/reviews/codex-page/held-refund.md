# Dragging Pay down the approved refunds also releases a blocked 4,625.75

**High · wrong saved payment list.** A clerk can mark a held refund for payment without ever seeing its row. The amount marked for the bank becomes 5,050.50 instead of 424.75. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Open [held38.xlsx](cases/held38.xlsx) in a fresh browser. Refunds is filtered to Review = OK. [Before filtering](cases/allcredits38.png), R13 had Hold in B3 and Block in D3. G1 adds all refunds marked Pay. G2 totals the visible refunds.
2. Click [D2, marked Pay](cases/beforedrag38a.png). Drag the small square at the bottom right of D2 to the middle of D5, the last visible Wait. Release and compare G1 with G2.
3. Choose File → Save As. Open [the download](cases/drag38b.xlsx) in a fresh browser. Open the Review filter and choose **Clear Filter From "Review"**. Select D3 and inspect R13 and G3.

**Observed.** [All three visible rows show Pay](cases/afterdrag38a.png). The bank total jumps from 245.50 to 5,050.50. G2 still shows 424.75. No warning appears. [Clearing the filter after reopening](cases/revealdrag38b.png) shows Hold beside Pay on R13. G3 confirms 4,625.75 on hold is included in the payment list.

**Expected.** R13 should keep Block. R12, R14 and R15 should give **245.50 + 138.25 + 41.00 = 424.75** for the bank. DNA Calc's `docs/design/front-end/ledger/clusters.md`, CL-04-18, says “filling filtered rows fills visible cells only”. Section 4 of `docs/user/classic-grid.md` also describes an overwrite review when filling occupied cells. Neither the drag nor the keyboard fill involved the clipboard.

**Frequency.** 2/2 fresh opens through dragging, saving, reopening and clearing the filter. On the first run, one Undo restored 245.50 and the two Wait entries. Redo returned the total to 5,050.50.

**Keyboard.** In two more fresh opens I selected D2:D5 and pressed Ctrl+D instead of dragging the handle. Both saved copies reopened with Pay in D3 and 5,050.50 in G1.

**Control.** From a fresh open, select D2:D5, choose Alt+Q → Visible Cells Only, type `Pay` and press Ctrl+Enter. Both G1 and G2 give 424.75. [After saving, reopening and clearing the filter](cases/revealsafe38e.png), D3 still says Block and G3 is zero.

**Two views.** In two further fresh opens I selected D2 and chose Side by side with → Board, with Refund as Total. After the same drag in Grid, [Board showed R13 under Hold with Action Pay](cases/bothrefund38.png). One Undo returned R13 to Block in both runs.

## With a Stop rule

1. Open [the unfiltered register with validation](cases/blockpay38.xlsx) in a fresh session. D2:D5 have the custom Stop rule `=OR(B2="OK",D2="Block")`. Try typing Pay in D3. After [the refusal](cases/reject38.png) press Escape.
2. In Review untick Hold and click OK. Drag D2’s fill handle to D5 as above. Save As, open [the result](cases/blocked38b.xlsx) in a fresh session and clear the Review filter.
3. Select G3 and choose Data → Data Validation → Circle Invalid Data.

In 2/2 fresh runs with the rule, dragging still gave 5,050.50. After reopening, [Grid circled Pay in D3](cases/auditblocked38b.png) in both. I also verified the direct-entry refusal twice, once when setting up the rule and once before the second drag. The issue is that the fill reaches a filtered-out row at all. The rule gives the clerk a way to detect the error afterward.
