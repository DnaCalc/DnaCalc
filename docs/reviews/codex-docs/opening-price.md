# Saving the approved price still opens the file on the old estimate

**Confusion — the first price the next reader sees is 100, although the approved price is 160.** Both sheet values are saved correctly. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. With the unpacked CLI on PATH, put [estimate.xlsx](cases/pricetabs/estimate.xlsx) and [approved.xlsx](cases/pricetabs/approved.xlsx) in a new folder. These have the same two sheets in the same order. Only the opening tab differs.
2. Follow the terminal introduction in `docs/user/README.md` and run `dnacalc tui estimate.xlsx`. Check Estimate shows 100. Press Ctrl+Page Down to reach Approved, then Down and Right to B2. Change 150 to 160, press Enter and Ctrl+S. Wait for Saved, then press Ctrl+Q.
3. Run `dnacalc tui estimate.xlsx` again and check the opening tab. Quit. Run `dnacalc text estimate.xlsx` to confirm both prices. The [edited file](cases/pricetabs/tui-approved.xlsx) also reproduces the opening screen.
4. Repeat from approved.xlsx, switching to Estimate with Ctrl+Page Up and entering 110. Alternatively run [tab13.py](cases/pricetabs/tab13.py) with Python 3 and pexpect on fresh files. It uses copies and prints the stored activeTab from xl/workbook.xml.

| Initially open | At save | On reopening | Stored activeTab |
|---|---|---|---|
| Estimate 100 | Approved 160 | **Estimate 100** | 0 |
| Approved 150 | Estimate 110 | **Approved 150** | 1 |

**Observed** — Both saves keep the original opening tab. The terminal reads either saved choice correctly. A program following “Excel's object model” sees the same thing after explicitly calling Worksheet.Activate and verifying ActiveSheet before saving.

**Expected** — When preparing a file for a reader I expect the sheet selected at save to open first. Keeping the initial view might be deliberate. The terminal and library guides should say that selecting the final sheet before saving does not set the opening tab here. Tell the recipient which tab to use and have scripts select it by name on each open. This uses two existing sheets, with no Add or bare workbook address writes.

**Reproduction** — 2/2 fresh folders in each direction, eight clean terminal sessions. In both folders the published Python and Node libraries also gave both rows. With the packages installed as in the language guides, run [price13.py](cases/pricetabs/price13.py) with `python3 price13.py` or [price13.mjs](cases/pricetabs/price13.mjs) with `node price13.mjs`. Both scripts reopen each output in a fresh engine.
