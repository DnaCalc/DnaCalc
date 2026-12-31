# Two shifts lose 18 hours when copied from a timesheet entered with milliseconds

**High for payroll.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Terminal and file commands in `docs/user/README.md` and `docs/guide/LINUX.md` at `40ddd1ca17fc219d951dcbf101d683804d859e50`.

1. In an empty folder put the released CLI on PATH and copy in [pay.xlsx](cases/pay45/pay.xlsx) and [elapsed.xlsx](cases/pay45/elapsed.xlsx). Both pay 75 per hour. B2:B3 are blank with General format in pay.xlsx. In elapsed.xlsx they have the format `[h]:mm:ss.000`.
2. Run `dnacalc set pay.xlsx B2 08:30:00.000 B3 10:30:00.000 --out precise.xlsx --json`. Check the [source](cases/pay45/sample-precise.xlsx) with `dnacalc print precise.xlsx --out precise.pdf`. The total is 19 hours and 1,425.
3. In a 120×24 terminal run `dnacalc tui precise.xlsx`. Press Right, Down and Shift+Down to select B2:B3. Press Ctrl+C and leave with Ctrl+Q.
4. Run `cp pay.xlsx precise-copy.xlsx` and `dnacalc tui precise-copy.xlsx`. Press Right and Down to B2. Use the terminal's own paste command. Press Ctrl+S, wait for Saved and exit with Ctrl+Q.
5. Run `dnacalc print precise-copy.xlsx --out copy.pdf`, `dnacalc get precise-copy.xlsx B2 B3 B4 C4 --json` and `dnacalc diff precise-copy.xlsx` on [the copy](cases/pay45/sample-precise-copy.xlsx). Repeat from fresh files omitting the two .000 endings, then keeping them and using elapsed.xlsx as the source template.

| Source template and entry | Text sent for Monday and Tuesday | Hours saved after paste | Pay |
|---|---|---:|---:|
| General, with .000 | 30:00.0 and 30:00.0 | **1** | **75** |
| General, whole seconds | 8:30:00 and 10:30:00 | 19 | 1,425 |
| Elapsed hours, with .000 | 8:30:00.000 and 10:30:00.000 | 19 | 1,425 |

**Observed** — Adding .000 leaves both stored numbers intact but selects `mm:ss.0`. The two daily entries already look identical on the original print, beside pay of 637.50 and 787.50. The clipboard contains exactly those minutes and seconds. The paste records half an hour each. All four formulas pass diff. With .500 instead the pay falls from 1,425.02 to 75.02.

**Expected** — The two shifts should remain distinguishable and pay for 19 hours. The Linux guide should warn that terminal text transfer uses the displayed time and that entering fractional seconds into General can hide all hours. Give both sheets an elapsed-hours format before entering durations. Formatting only the source protected this transfer, but the new General cells again displayed just minutes and seconds. Whether Excel chooses the same initial format is unverified.

**Reproduction** — 2/2 independent folders, five transfers in each. All corresponding workbooks matched byte for byte and all 20 PDF totals agreed with their own saved results. To repeat without a desktop clipboard, run [transfer.py](cases/pay45/transfer.py) with Python 3 and pexpect beside the two blank forms. It passes the exact text between private terminals. [make.py](cases/pay45/make.py) recreates the forms with the 0.3.1 Python wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`.
