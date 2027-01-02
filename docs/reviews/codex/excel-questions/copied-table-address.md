# What name does Excel give the copy of K?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** Copy Sheet and Paste use `K_3`, then `K_4`, for both `name` and `displayName`. The copy of `K_` is `K__3`. The recording does not establish a general rule for other names.

Use Excel for Windows in Automatic with A1 references. Record the build, region, any refusal, the table names shown on Table Design and the formulas and results on the original sheet. Use a new workbook for each trial.

1. Enter `Count` in A1, 11 in A2 and 47 in K3. Make A1:A2 a table with headers named `K`. In G1 enter `=IFERROR(K3,0)` and in G2 enter `=IFERROR($K$3,0)`.
2. Copy the sheet to the end of this workbook. What name does the copied table get? Save a copy. What are the second table's `name` and `displayName` in the XLSX?
3. Delete the copied sheet. Does G1 still follow K3? Change K3 to 53, calculate in full, save and reopen. Record G1:G2 and the saved formulas.
4. Start again. Instead of copying the sheet, copy A1:A2 and paste the entire table at D1. If Excel creates a table, record its names. Rename it to `Robins`, change D2 to 29 and K3 to 53. What do G1:G2 show after reopening? Repeat with Convert to Range in place of Rename.
5. Separately, enter `=K3` in G1 before copying the sheet and in G2 on the original after copying. Change A2 on the copy to 29 and K3 on the original to 53. Do the two formulas on the original still agree? Does either saved formula include `[]`?

Repeat the first three steps with `K_` as the original table name. [Microsoft's naming rule](https://support.microsoft.com/en-us/office/using-structured-references-with-excel-tables-f5ed2452-2337-4f71-bed3-c8ae6d2b276e) excludes cell addresses. The question is how Excel names the copy. [DNA Calc results](../copied-table-address.md)
