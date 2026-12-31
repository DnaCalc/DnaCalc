# Grid rejects a corrected list that brings payments down from 850 to 575

**Medium · blocked correction.** A clerk pasting three payment statuses from a text list is told the correction breaks the budget rule. The same three statuses pass when entered by hand. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh session open [bursary43.xlsx](cases/bursary43.xlsx). The Payments sheet has a budget of 1,000. P01 is Paid for 600. P02 for 250 and P03 for 325 are Approved.
2. Type `Paid` in B3 and press Enter. Check [850 paid and 150 left](cases/beforeswapout43a.png).
3. The payment list has been corrected. P01 is still awaiting payment and P03 has been paid. Copy just the following three lines from plain text, with no final blank line. Click B2 and press Ctrl+V once.

   ```text
   Approved
   Paid
   Paid
   ```

4. Check the message at the foot of the window, B2:B4 and F2:F3. Save As and open [the download](cases/swapout43b.xlsx) in a fresh session.
5. For comparison, start fresh at step 1, repeat step 2, then type `Approved` in B2 followed by `Paid` in B4. Save As, reopen and choose Data → Data Validation → Circle Invalid Data.

**Observed.** The paste gives a [validation error](cases/errswapout43a.png). [The old list stays in place](cases/endswapout43b.png), with 850 paid. The manual correction [reopens with 575 paid, 425 left and no invalid cells](cases/invalidswapout43c.png).

**Expected.** Accept the correction. The only rule on B2:B4 is a custom Stop rule, `=AND(OR(B2="Paid",B2="Approved"),SUMIF(B$2:B$4,"Paid",C$2:C$4)<=F$1)` in B2. Every label is allowed and the final sum is 250 + 325 = 575. Even processing the lines top to bottom would first release the 600, leaving room for 325.

**Frequency.** 2/2 fresh opens rejected the paste and saved the old list. I reopened the second download. One fresh manual comparison passed through reopening.

**Scope.** This uses the browser’s plain-text clipboard. The tracker entry dc-971p.40 describes paste as skipping destination validation. Here even a valid list is blocked. In the other direction, pasting two lines of `Paid` at B3 directly after step 1 [saved 1,175](cases/plain43b.xlsx) in 2/2 fresh opens. [Grid circled all three on reopening](cases/invalidplain43b.png). Whether Excel checks that second paste is an [open question](excel-questions.md).
