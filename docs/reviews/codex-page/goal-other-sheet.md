# Goal Seek rejects the principal it just picked on another sheet

**Medium · dead end.** A loan calculator with separate input and repayment sheets needs an extra formula to finish the search. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start a blank book. Enter `Principal` in A1 and `120000` in B1 on Sheet1.
2. Click **+** for Sheet2. Enter `Payment` in A1 and `=PMT(12%/12,24,-Sheet1!B1)` in B1. Check [the payment of 5,648.82](cases/monthly.png).
3. Select B1 on Sheet2. Press Alt+Q, search for Goal Seek and press Enter. Leave Set cell alone. Tab to To value, type `5000` and Tab to By changing cell.
4. Click the Sheet1 tab, then B1. The box now contains `Sheet1!$B$1`. Click OK.
5. For comparison, cancel, go to Sheet1 and enter `=Sheet2!B1` in B2. Run Goal Seek on B2 with the same target and type `B1` as the changing cell.

**Observed.** Step 4 stops at [“Reference isn't valid.”](cases/refused.png) Neither value changes. Step 5 [solves the same loan](cases/solved.png) at 106216.936288139. Undo restores 120000 and Redo restores the solution.

**Expected.** The dialog should accept the reference it supplies. The payment already uses that exact input. At 1% per month the principal for 24 end-of-month payments is 5000 × (1 − 1.01⁻²⁴) ÷ 0.01 = 106216.936288139. If the dialog only supports one sheet, it should say so when choosing the input. This is a discrepancy in DNA Calc's own picker and search. I haven't compared Excel's dialog.

**Frequency.** 2/2 fresh workbooks through step 5 and Undo/Redo. Saved and reopened the second solution and checked the principal and $5,000.00 payment.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh loans. The picked reference Sheet1!$B$1 was still refused. Both same-sheet link controls solved the payment at about 106,216.94 principal, including after Undo and Redo.
