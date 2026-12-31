# Copying a schedule through JavaScript merges two starts and drops a fee

**High for schedules recorded in UTC.** Documentation gap in `docs/guide/libraries/javascript.md` at `c5ae92db9d107392081215c8ee7e35312d30ba49` and the released `formulas.d.ts`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the local release with `npm install ./dnacalc-*.tgz`. Put [shift.mjs](cases/shift24/shift.mjs) beside it. Run `TZ=UTC node shift.mjs`. It makes five hourly starts from 00:30 to 04:30 on 29 March 2026 with DATE and TIME. The schedule uses UTC throughout. Each start before 02:00 earns a fee of 75.
2. Compare three ways of using the same times. E calculates fees from the original starts in A. F uses copies in B made by passing each value through the package’s `toDate` and writing the resulting Date. G uses the unmodified serial numbers copied to H. The script also prints `toSerial(date)` as in the guide’s Settings section. All three totals are 150.
3. Run `TZ=Europe/London node shift.mjs` with the same inputs. Compare C3:D4 and E7:G7 after saving, reopening and calculating in full.
4. Run `dnacalc text schedule.xlsx` and `dnacalc diff schedule.xlsx` on [the second result](cases/shift24/schedule.xlsx) with linux-v0.3.0 at `f1f21a8a`.

**Observed** — The worksheet gives 01:30 and 02:30. Both JavaScript Dates show 02:30. The first serial changes from 46110.0625 to 46110.104166666664. The fee for that row disappears. Totals are **150, 75, 150** and all 33 formulas pass diff. The other four times are unchanged.

**Expected** — The package describes `toDate` as giving a Date that shows what the cell shows. The guide should qualify that promise. The local clock skips 01:30 in this run. JavaScript normalizes it to 02:30 even though the worksheet can store either number. This is a limitation of using local Date objects. No conversion between time zones was requested. Keep the serial number when copying spreadsheet times, especially when their stated zone differs from the machine’s.

**Reproduction** — 2/2 fresh installations with separate Node processes for both time zones. Files from matching zones were byte-identical across runs.
