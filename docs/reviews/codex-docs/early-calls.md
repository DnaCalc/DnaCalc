# Updating inputs runs a custom function on intermediate values before the first read

**Confusion with a cost for batch imports.** Libraries-v0.3.1 (`acc14436`), Linux x86-64, guides at `588c3093`.

1. In a fresh folder install the release wheel or Node package per the language guide. Copy [early-calls.py](cases/early-calls.py) or [early-calls.mjs](cases/early-calls.mjs) and run it with Python 3 or Node.
2. The script registers the guide's RATE_FOR with a list recording each score passed in. In a new workbook write 690 to A1 and `=RATE_FOR(A1)` to B1. Print the list without reading any cells.
3. Write 698, 699 and 701 to A1 in separate calls. Print the list again. Then read B1 once.

**Observed** — The list already contains 690 after entering the formula and all four scores before the first read. Reading B1 gives the correct 0.0925 and adds no call. An expensive function runs on three intermediate inputs the caller never uses.

**Expected** — Following “Nothing calculates before you read” in `docs/guide/libraries/README.md`, the list should stay empty until the first read. The automatic calculation described in `tools/model-drive/README.md` matches what actually happens. The library guide needs to explain that a write can call the program's functions immediately, even during setup. This is distinct from [reading stale data in manual mode](manual-payment.md).

**Reproduction** — 2/2 new workbooks in fresh processes and directories in each of Python and JavaScript.
