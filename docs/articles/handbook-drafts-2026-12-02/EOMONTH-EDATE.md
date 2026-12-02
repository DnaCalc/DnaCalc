# EOMONTH and EDATE: the target year wraps at 65,536

**Statement.** For a huge month offset, EOMONTH and EDATE do not fail as soon as the target year
passes 9999. The target year is taken modulo 65,536: if the wrapped year is a valid Excel year
the functions answer a date in it, otherwise `#NUM!`. `=EOMONTH(1, 200608625)` is 2,083,891
(30 June 7605), because the unwrapped year 16,719,285 is 255 x 65,536 + 7,605.

**Status.** Measured; rule inferred. An earlier measured "cap" at year 141,071 is explained by it.

## Repros

| Call | Excel | Unwrapped year -> wrapped |
|---|---|---|
| `EOMONTH(1, 200608625.58…)` (`0x41a7ea16e32998c1`, the fuzz row) | 2083891 (`0x413fcc3300000000`) | 16,719,285 -> 7605 |
| `EOMONTH(1, 200608624)` | `0x413fcc1500000000` | |
| `EOMONTH(50000, 200608625)` | `0x414047b600000000` | |
| `EDATE(1, 200608625)` | `0x413fcc1600000000` | |
| `EOMONTH(1, 2359296)` | 31 | 198,508 = 3 x 65,536 + 1900 |
| `EOMONTH(1, 12884901888)`, `EOMONTH(1, 25769017344)` | 31 | whole multiples of 65,536 years |
| `EDATE(1, 25769017344)` | 1 | |
| `EOMONTH(1, 25769017356)` | 397 (`0x4078d00000000000`) | one year past a multiple |
| `EOMONTH(1, 200000000)` | `#NUM!` | 16,668,566 -> 22,422, not a valid year |
| `EOMONTH(1, 25769803776)`, `EDATE(1, 25769803776)`, `EOMONTH(1, 1e15)` | `#NUM!` | year 2^31 and beyond |
| `EOMONTH(2958465, -786432)` | `#NUM!` | negative year |

## What Excel does

The target year is computed as a 32-bit integer (overflow there is `#NUM!`, so is a negative
year) and then used as a 16-bit quantity. The day is clamped with the month length of the year
*before* the wrap (year 67,436 is a leap year, so 1900 + 65,536 has a 29 February). The previously
recorded limit, "years up to 141,071 work", was this wrap seen from one side: 141,071 = 2 x 65,536
+ 9999, and year 141,072 wraps to 10,000, the first invalid one.

At the phantom day (asked by fab4, 2026-12-02): `EOMONTH(d, 0)` for d = 32, 59, 60 is 59 and for
d = 61 is 91; `EDATE(31, 1)`, `EDATE(30, 1)`, `EDATE(29, 1)`, `EDATE(91, -1)`, `EDATE(90, -1)` and
`EDATE(1520, -48)` are all 59; `EDATE(60, 12)` is 425 and `EDATE(60, 48)` is 1521. February 1900
ends on serial 59 for both functions; serial 60 is never produced. DNA Calc was not run on these
rows (owner dc-c9jbu).

## Source

Commit 714a3383c (dc-j9k.737, lane pxl21; 42 fuzz rows in the cluster); test
`edate_eomonth_wrap_year_beyond_old_cap` in `crates/calc-func/src/ported/date_kernels.rs`.
