# STANDARDIZE and IMSUB: one operation, rounded twice

**Statement.** Even one-line functions carry Excel's extended-precision arithmetic. STANDARDIZE's
quotient and IMSUB's two differences are formed with a 64-bit significand and then stored as
doubles. Rounding twice differs from rounding once by one ulp, on the rare inputs where the 64-bit
result lands on a 53-bit tie.

**Status.** Measured on one fuzz row each (Excel 16.0.20625; not re-asked through Touchstone by
the fixing lanes); rule inferred and shared with IMSUM, which was measured earlier.

## Repros

| Call | Excel |
|---|---|
| `STANDARDIZE(x, mean, sd)` with bits `e860000000000000`, `bfb999999999999a`, `7fefffffffffffff` | `0xa860000000000000` |
| `IMSUB(9.000000000000002, -9007199254740996)` (bits `4022000000000001`, `c340000000000002`) | `"9007199254741000"` (the double 9007199254741004; a single rounding gives …1006, which prints as `9007199254741010`) |

## What Excel does

`STANDARDIZE = st(st(x - mean) / sd)`; `IMSUB` real and imaginary parts are each `st(a - b)`,
where the inner operation is rounded to 64 bits and `st` rounds that to 53. In the IMSUB row the
exact difference 9007199254741005.000000000000002 rounds to …1005 at 64 bits (the 2e-15 is lost),
which is a tie at 53 bits and goes to the even neighbour …1004; a single correct rounding would
see the 2e-15 and go up to …1006.

## Source

Commits 331ea6b59 (dc-j9k.666) and 97ae637b0 (dc-j9k.739, lane sk21); tests
`standardize_quotient_is_x87_double_rounded` and `imsub_real_difference_is_the_x87_difference`.
