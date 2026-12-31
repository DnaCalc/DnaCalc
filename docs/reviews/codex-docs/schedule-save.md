# The terminal shows the last instalment date and says Saved, but the file has no due dates

**High for handing a schedule to a script.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`. The formulas and the new input survive. Readers that use the saved results lose 242 numbers.

1. In a fresh folder put the released CLI on PATH. Copy [schedule.xlsx](cases/save34/schedule.xlsx) and [app.json](cases/save34/app.json) there. This is a 250,000 loan with 240 monthly payments in advance, automatic calculation and the 1904 calendar. Run `dnacalc skin validate app.json --workbook schedule.xlsx` and `dnacalc diff schedule.xlsx`. All five bindings and 1,447 formulas pass.
2. Copy schedule.xlsx to early.xlsx. Run `dnacalc tui early.xlsx --app` at 110 columns by 25 rows. Wait for the annual rate 0.096455723. Press Tab to Start, type `2028-01-31`, then press Enter and Ctrl+S in quick succession. Wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc text early.xlsx`, `dnacalc diff early.xlsx` and `dnacalc get early.xlsx B2 B3 B242 J6 J7 --json`. Compare the saved and calculated columns. Repeat from the original, waiting for the revised dates before saving.
4. Repeat both ways in the grid with `dnacalc tui` and the copied filename. Use Right and Down to reach B2. For repeatable timing put [save.py](cases/save34/save.py) beside schedule.xlsx and run `python3 save.py` with pexpect installed. It sends Enter and Ctrl+S together or half a second apart, then waits for Saved before quitting.
5. Compare `dnacalc set schedule.xlsx B2 2028-01-31 --out cli.xlsx` and `dnacalc recalc early.xlsx --out recalc.xlsx`. Run diff on both files.

| Save | First and last due dates on disk | XNPV and XIRR on disk | Formula matches |
|---|---|---|---:|
| [Immediate](cases/save34/app-early.xlsx), either view | Both missing | Both missing | 1,205 |
| [After calculation](cases/save34/app-late.xlsx), either view | 31 Jan 2028 and 31 Dec 2047 | 6,554.77 and 9.6489% | 1,447 |
| CLI set or recalc | Same dates | Same numbers | 1,447 |

**Observed** — The App displayed 2047-12-31 before Saved in both runs. Both early files kept the new B2 but omitted every saved value in B3:B242 and J6:J7. Diff exited 1 with 242 missing and zero refused. In the released Python 0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, opening either early file and reading `book.application.get("Range", "J6").Value2` first returned None. Reading `book["J6"]` then gave 6554.765030027728. All six revised schedules printed identically because print recalculates.

**Expected** — The skinning guide says Enter writes the input and automatic calculation updates the results. A successful save should include those results or warn that calculation is unfinished. The terminal introduction in the Omarchy README should tell readers to wait for calculation **before** Ctrl+S. Checking the final date when Saved appears is too late. The Linux guide's diff catches the problem and recalc with a new output file restores the values.

**Reproduction** — 2/2 fresh folders per view with immediate saving, 0/2 per view after half a second. Verified all 14 files against the worksheet XML. In a separate sweep with a 40 ms pause it happened once in 40 terminal sessions across 20 loans. Timing varies with the workbook and the machine.
