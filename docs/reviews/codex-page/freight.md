# What-if quotes a weight for a freight charge the tariff can never give

**High · wrong advice.** A clerk trying to match an invoice gets a specific weight for an impossible price. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a new blank Grid enter Weight in A1, 9.9 in B1, Freight in A2 and `=IF(B1<=10,75,125)` in B2.
2. Select B2, switch to What-if and enter 100 in Target under Freight.
3. Under **What does it take?** click the recommended weight. Read **You try** and the recommendation together.
4. Click **Enter in cells**. Check B1 and B2 in Grid. Undo, Redo, Save As and reopen [the workbook](cases/freight.xlsx).

**Observed.** The [same screen](cases/freightproof.png) says “For Freight to be 100: Weight 9.999” and “With Weight 9.999, Freight stays 75.” The button writes 9.999. Undo brings back 9.9. Redo and [reopening](cases/freightsaved.png) keep 9.999 and a charge of 75.

**Expected.** Say that no weight reaches 100. At or below 10 the price is 75. Above 10 it is 125. The What-if design in `docs/design/front-end/WHAT_IF.md`, “What does it take?”, calls for an input that alone reaches the target. Extra digits cannot make this price possible. In the same saved example [Goal Seek warned](cases/refuse100.png) when asked for 100 in B2 by changing B1.

**Frequency.** 2/2 fresh workbooks through Save As, plus a fresh reopen of the first download. As a control with `=B1*10`, What-if suggested 10 and the trial returned 100. In the earlier [rate example](whatif-rate.md) the button reaches the target despite its rounded caption. Here the trial and committed result both miss.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts through the recommendation. Click Explore after switching to What-if. For a target of 100 both runs still proposed 9.999, which is below 10 and costs 75.
