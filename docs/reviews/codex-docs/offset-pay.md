# A one-hour job pays −150 when Python imports two timestamps with different UTC offsets

**High for timesheets.** Documentation gap in `docs/guide/libraries/python.md` and the shared library guide at `c5ae92db9d107392081215c8ee7e35312d30ba49`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. CLI checks with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In an empty folder install the release wheel and npm archive as in the language guides. Run `TZ=UTC python3 pay.py` with [pay.py](cases/time26/pay.py). On 24 December the shift starts at 09:30 +02:00 and ends at 08:30 +00:00. Check the elapsed hours printed before writing any cells.
2. Compare the two individual datetime assignments in row 2 with the same pair written as a list in row 3. Row 4 converts the start to UTC first. Python checks that the two start timestamps are equal. Each row rounds the difference in hours to two decimals and multiplies it by 150.
3. Run `TZ=UTC node pay.mjs` with [pay.mjs](cases/time26/pay.mjs) for the same two timestamps, both as individual Date objects and as a list. Both programs save, reopen in a new engine and calculate fully.
4. Run `dnacalc print hours.xlsx --out hours.pdf`, `dnacalc diff hours.xlsx` and `dnacalc diff node.xlsx`. Inspect the saved values with `dnacalc text` on [hours.xlsx](cases/time26/hours.xlsx) and [node.xlsx](cases/time26/node.xlsx).

**Observed** — Both programs begin with one hour. Python's first two rows print 09:30 to 08:30, −1 hour and **−150**. Row 4 prints 07:30 to 08:30, 1 hour and **150**. Node saves 1 hour and 150 both ways. All ten formulas pass diff.

**Expected** — The job lasts one hour regardless of how the starting instant was written. The Python wheel drops the offset while retaining the clock digits. The JavaScript declaration describes using the machine's local time. The guides should explain that a spreadsheet date has no time zone and that these inputs become different numbers before calculation. For elapsed hours, convert both Python timestamps to UTC with `astimezone(timezone.utc)` before assignment. Setting TZ alone did not do that. There is no daylight saving transition or volatile formula in this example.

**Reproduction** — 2/2 fresh installations per language. Both pairs of output workbooks matched byte for byte between runs.
