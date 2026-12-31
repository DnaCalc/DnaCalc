# A macro run just after midnight marks today’s entry as a future transaction

**High for overnight processing.** Linux CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Linux guide and preview sample at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the unpacked CLI on PATH. In a new directory copy [datestamp.sh](cases/dates/datestamp.sh) and run `bash datestamp.sh /path/to/DnaCalc` with the actual checkout. It uses the supplied `apps/dna-calc-preview/tests/fixtures/macro-callbacks.xlsm`. No system clock or system setting changes.
2. The script uses `dnacalc set` to put `=TODAY()` in C4 and a comparison of B4 with C4 in D4. It runs `dnacalc run check.xlsm --macro Module1.Ring --macro-level guarded --out result.xlsm --json`. Ring writes the date part of VBA Now in B4.
3. Compare the saved cells printed by `dnacalc text result.xlsm` for UTC, UTC+12 and UTC−12. One of the latter two has a different local date from UTC. To see the same effect locally in South Africa, run during the first two hours after midnight.

| Local run | Macro B4 | Worksheet C4 | Saved D4 |
|---|---|---|---|
| 29 Dec, 23:59 SAST | 46385 | 46385 | Today |
| 30 Dec, 00:00 SAST | 46386 | 46385 | Future |
| UTC control | 46385 | 46385 | Today |

**Observed** — The command succeeds. The macro takes the local date while the worksheet takes the UTC date. The disagreement starts at local midnight. The same test under Asia/Tokyo also produced Future with both JIT and VM3.

**Expected** — Both dates describe the same moment in one workbook. A comparison meant to catch future entries should say Today for a stamp just made. The CLI help mentions UTC for NOW and TODAY. The Linux guide's macro section should explain that VBA Now uses a different clock convention, including the effect on saved results. Running the CLI with `TZ=UTC` aligned the dates here when UTC was the intended business day.

**Reproduction** — 2/2 independent fresh directories with the three time zones, then 2/2 new local processes on each side of midnight. No library clock override, scheduled callback or add-in was involved.
