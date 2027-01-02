# Does Text to Columns stop at a spill result?

**Yes.** [Windows set 37](../../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37) records “You can't change part of an array.” No fields are written. The separate Date choice overrides a Text format.

Use Excel for Windows with Automatic calculation. Record the build, region, any prompts, and the cells before and after Finish, Undo, Redo and XLSX reopen. Use a fresh worksheet for each variant.

1. In A1 put `Lake;29`. In C1 put `=SEQUENCE(3,1,11,18)`. In E1 and E2 put `=SUM(C2:C3)` and `=COUNT(C2:C3)`. Check 11, 29 and 47 in C and 76 and 2 in E.
2. Select A1. Choose Data > Text to Columns, delimited, semicolon, General for both fields, destination B2. Finish. Is there a warning or a refusal? If prompted, decline. Are both B2 and C2 untouched? In another copy accept any prompt. What do C1:C3 and E1:E2 show? Is C2 part of the spill?
3. Repeat with `Lake;76`, then with `=11`, `=29` and `=47` in separate cells instead of one spill. Compare with skipping the second field and with choosing B4 as the destination.

[DNA Calc results](../split-guard.md)

## Does choosing Date override the old Text format?

1. Enter `'14/12/2026` in both A1 and A2, 11 in B1 and 29 in B2. Format A1 as `yyyy-mm-dd` and A2 as Text. Put `=COUNT(A1:A2)` in E1 and `=IF(ISNUMBER(A1),B1,0)+IF(ISNUMBER(A2),B2,0)` in E2.
2. Run Text to Columns on A1:A2, delimited by Tab, no actual tabs, **Date: DMY**, destination A1. Are both results numeric dates? Record the displayed dates, stored types, formats and E1:E2. Check again after reopening. Repeat with the formats exchanged and both cells General. Also try a blank destination C1:C2 with those formats and adjust the formulas to read C.

On DNA Calc 0ed078a29 and 27f4a7b22 both dates displayed `2026-12-14` in the first example. A1 held 46370 and A2 held text. E1 gave 1 and E2 gave 11. Exchanging formats gave 1 and 29. Two General cells gave 2 and 40.

The [workbook command](../../../../crates/calc-skin-host/src/batch.rs#L2274-L2288) now makes a date in a Text cell. On `10abf90b0` all 384 trials gave two numeric dates and results 2 and 40, including after Undo and Redo and reopening. All 384 previously Text-formatted destinations stored 46370 with short date format 14. The other 384 kept 192 explicit ISO formats and received 192 short dates.
