# COUPDAYS: 1900-02-28 is not a month end

**Statement.** Excel's 1900 date system has a 29 February 1900 (serial 60) that never existed. In
the coupon functions this makes 28 February 1900 (serial 59) an ordinary day, not the last day of
its month, so a coupon schedule that reaches it keeps "the 28th" in earlier months instead of
month ends. `=COUPDAYS(1,59,4,1)` is 92 (28 November 1899 to 28 February 1900), not 90
(30 November to 28 February).

**Status.** Measured; rule inferred from the rows below.

## Repros (settlement, maturity, frequency, basis as serials)

| Call | Excel | Note |
|---|---|---|
| `COUPDAYS(1,59,4,1)` | 92 | the fuzz row; a true calendar gives 90 |
| `COUPDAYS(1,60,4,1)`, `COUPDAYS(1,61,4,1)` | 90, 90 | the phantom day steps back as 1 March |
| `COUPDAYS(1,425,4,1)` (maturity 1901-02-28) | 92 | the schedule passes 1900-02-28 and loses the month end |
| `COUPDAYS(30,m,2,1)`, m = 424, 425, 790, 1519, 1520 | 184 each | the 27th or 28th of August 1899 to the same day of February 1900 |
| `COUPDAYS(1,m,4,0)`, m = 59, 60, 61 | 90 each | 30/360: 360 / frequency |
| `COUPNCD(1,m,4,1)`, m = 59, 60, 61, 425 | 59, 60, 61, 59 | a month-end maturity lands on serial 59, not 60 |
| `COUPNCD(30,m,2,1)`, m = 424, 425, 790, 1519, 1520 | 58, 59, 59, 58, 59 | |
| `COUPDAYSNC(1,m,4,1)`, m = 59, 60, 61, 425 | 58, 59, 60, 58 | |
| `COUPDAYSNC(1,m,4,0)`, m = 59, 60, 61 | 59, 58, 60 | 30/360 |
| `COUPDAYBS(1,m,4,1)` and `(1,m,4,0)` | 1 each | the previous coupon is before serial 0 and reads as 0 |
| `COUPPCD` for every row above | 0 | |
| `COUPNUM` for every row above | `#NUM!` | previous coupon at serial 0 |

The first row is from the fuzz sweep and lane pxl23; the others were asked by lane fab4 on
2026-12-02 (`~/codex-runs/fab4/probes/p3.out` on dna-koderbot). DNA Calc was not run on the fab4
rows (no build on that host): by reading `coupon_family.rs` the COUPDAYS rows follow from the
rule below; the others are for the owner to run (dc-c9jbu).

## What Excel does

Two calendars are in play. Month lengths come from the true calendar (February 1900 has 28 days:
a month-end schedule lands on serial 59, never 60). The month-end test on a coupon date uses
Excel's own calendar, where the day after 28 February 1900 is the 29th. COUPDAYS with basis 1
walks back from maturity one period at a time with clamped month shifts, then measures one
period back from the next coupon date, keeping month ends only if that date is one. At serial
59 it is not, so the period starts on the 28th.

## Source

Commit 8b27a7827 (dc-j9k.750, lane pxl23): `=COUPDAYS(1,59,4,1)` 90 -> 92; test
`coupdays_feb_28_1900_is_not_a_month_end` in `crates/calc-func/src/ported/coupon_family.rs`.
