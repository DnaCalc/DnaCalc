# Receive payment posts an 850 deposit as a refund after a different list becomes a table

**High · wrong saved payment.** A shop’s cash balance falls to 335 instead of rising to 2,035. Neither table was named by the user. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [cashin19.xlsx](cases/cashin19.xlsx) in a fresh session. Deposits has a table with two receipts, 900 and 460. Refunds has two payments out, 100 and 75, in ordinary cells. The balance in Refunds!F2 is 1,185.
2. Switch to App. In **Receive payment**, enter Ref `D03`, Item `Deposit`, Amount `850`. Tab out of Amount. Leave [the form](cases/dep19a.png) unsubmitted.
3. Switch to Grid → Deposits. Select A2. Choose Table Design → Convert to Range → Yes. This leaves both receipts in place.
4. On Refunds select B2, press Ctrl+T and accept the default table with headers. Check Table Design. DNA Calc has [assigned Table1 to Refunds](cases/refunds19a.png), the old name of the deposits table.
5. Return to App. Check the [same form and pending values](cases/depout19b.png) and click Submit once. Return to Grid → Refunds. Check A4:C4 and F1:F2. Save As and open [the download](cases/post19b.xlsx) in a fresh session. Inspect both sheets.

**Observed.** Receive payment [confirms the addition](cases/bankout19b.png) and clears the form. Received stays at 1,360. [D03 appears under Refunds](cases/refundback19b.png), raising them to 1,025. [Deposits has no new row](cases/payback19b.png). The sheet subtracts 1,025 from 1,360 and saves 335. The form gave no warning that its destination had changed.

**Expected.** The entry form was made for the deposits table. The App guide in `docs/design/front-end/MINI_APPS.md` describes a form that adds a row to its table. Once the table becomes ordinary cells, the form should keep the draft and explain that its destination is unavailable. Automatically assigning the same name to an unrelated list should never authorise a payment into that list. A deposit of 850 would bring receipts to 2,210, leaving 2,035 after refunds.

**Frequency.** 2/2 fresh starts through submission, saving and fresh reopening. In the first run [Undo restored 1,185](cases/undobank19a.png) and Redo returned to 335.

**Control.** I skipped only the conversion in step 3. The new Refunds table got the default name Table2. [D03 went to Deposits](cases/payin19c.png) and the [balance was 2,035](cases/correct19c.png).

**A fresh payment also goes to Refunds.** I repeated steps 3–4 without entering a draft and saved [the workbook at that point](cases/archive19.xlsx). Open it afresh, switch to App, [enter D03, Deposit, 850](cases/clerk19p.png) and submit. In 2/2 fresh opens the payment [went to Refunds](cases/new19q.png) and the balance fell to 335. [Saved result](cases/taken19q.xlsx). The clerk need never have seen the change of table.
