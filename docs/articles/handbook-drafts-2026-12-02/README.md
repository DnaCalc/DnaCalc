# Handbook drafts, 2026-12-02

One draft per function for the Excel Functions Handbook (`efh.function-note/v1`: statement, repros
with exact bits, what Excel does, status, source). Harvested by lane fab4 from the commits and
tracker notes of 2026-12-02. Every Excel answer below was read on Excel 16.0.20625.20142, Windows
64-bit, AMD Ryzen 7 4800H (AMD64 Family 23 Model 96), through Touchstone, unless the draft says
otherwise. "Status" uses the handbook's words: *measured* (Excel's answers), *inferred* (a rule
that reproduces the measured rows), *open* (a measured row no rule reproduces yet).

| Draft | Function | Kind | Commit, bead |
|---|---|---|---|
| [LAMBDA.md](LAMBDA.md) | LAMBDA, LET | limit | eb4c90277, dc-gvau3 |
| [GEOMEAN.md](GEOMEAN.md) | GEOMEAN | last bit, overflow route | 712a52db5, 22a7956e8; dc-j9k.728, dc-7zp9k, open dc-84ix7 |
| [COUPDAYS.md](COUPDAYS.md) | COUPDAYS and the COUP family | calendar | 8b27a7827, dc-j9k.750 |
| [FVSCHEDULE.md](FVSCHEDULE.md) | FVSCHEDULE | subnormal flush | a42284d57, dc-j9k.744 |
| [PV.md](PV.md) | PV | subnormal flush | 6d0ed2cd5, dc-j9k.741 |
| [UNICHAR.md](UNICHAR.md) | UNICHAR | error class | bb58a6f44, dc-j9k.746 |
| [EOMONTH-EDATE.md](EOMONTH-EDATE.md) | EOMONTH, EDATE | year wrap | 714a3383c, dc-j9k.737 |
| [FORECAST.ETS.SEASONALITY.md](FORECAST.ETS.SEASONALITY.md) | FORECAST.ETS.SEASONALITY | error class, **contradicted** | 1822694e8; open dc-4w7he |
| [BETA.DIST-lnB.md](BETA.DIST-lnB.md) | BETA.DIST and its callers | last bit, open | b18156ad1; open dc-7me49 |
| [STANDARDIZE-IMSUB.md](STANDARDIZE-IMSUB.md) | STANDARDIZE, IMSUB | double rounding | 331ea6b59, 97ae637b0 |

Not harvested: lane cx5's reading of `ln B` for both shapes above 8 and the `bratio` branch test
(dc-7me49), and lane cx3's FORECAST.ETS grid. Neither was on master when this was written
(2026-12-02 evening), and their reports are on dna-firehorse, which dna-koderbot could not resolve.
BETA.DIST-lnB.md holds what the tracker and master do show. Owner of the missing harvest: dc-c9jbu.
