# dc-oxh8w.9 Excel12 command operands (original calc-xll-fixture MyCommandProbe), Excel 16.0.20625, two fresh private-desktop trials, 38/38 rows equal

Rows: 19 cases x automatic/manual. Codes: Excel12 return `code kind payload` (code 0 xlretSuccess, 32 xlretFailed; kind 4 bool TRUE, 16 error). Snapshot cells are A1:E6 plus G1:J1 (see job.ps1); column F is not in the snapshot, so FORMULA to R1C6 shows no change here.

- INSERT omitted with nothing pending: TRUE, no change. With a copy pending on A1:B1 the copy is inserted at the selection (A6:B6 changed); with a cut pending, the cut cells move (A1:B1 and the rows below change). INSERT with shift 1 and a copy pending behaves as the omitted form.
- SELECT: same-sheet R2C2 TRUE; `Sheet2!R1C1` (other sheet, not active) and 3-D `Sheet1:Sheet2!R1C1` return xlretFailed with error 15 (#VALUE!); `[Book1]Sheet1!R2C2` returns xlretFailed with error 23 (#REF!) in this fresh Book.
- WORKBOOK.INSERT (with 1 or omitted), CALCULATE.DOCUMENT, FORMULA/SELECT/CLEAR with XL_INTL, XL_PROMPT and both flags: TRUE.
- ECHO with XL_PROMPT and TRUE: TRUE. DEFINE.NAME with XL_INTL and RUN of a missing name: the COM Application.Run call itself was rejected by Excel (0x80010001) in both trials after ECHO; those two cases are inconclusive (harness), to be rerun on a fresh Excel (owner dc-oxh8w.9).
Not done: xlcFormulaArray (ordinal not known), ALERT with XL_PROMPT (dialog on a private desktop), RUN with authored Function / macro-sheet reference / second operand (ww18 controls exist), Undo/event order.

Follow-up (followup-defname-run.jsonl, one trial, jobb.ps1): on a fresh Excel DEFINE.NAME("N9","=R1C1") with or without XL_INTL and RUN("NoSuchMacro") each return xlretFailed with error 15 (#VALUE!) and change no cell. RUN of the missing name with XL_PROMPT never returned: Excel showed a dialog on the private desktop (stopped by PID after 200 s), so prompt-flag command trials need the dialog monitor (owner dc-oxh8w.9, dc-17spk.15).
