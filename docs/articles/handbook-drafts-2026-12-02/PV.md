# PV: the annuity quotient is flushed before the timing factor

**Statement.** In PV with a nonzero rate, the payment term is `pmt * (1 + rate * type) *
(factor - 1) / rate`. Excel stores the quotient `(factor - 1) / rate` first; if that stored value
is subnormal it becomes zero, and the payment term vanishes even when the timing factor
`1 + rate * type` (huge for a huge rate) would have brought it back into range.

**Status.** Measured (two rows); rule inferred.

## Repros

| Call (rate, nper, pmt, fv, type) | Excel bits | Before the fix |
|---|---|---|
| bits `7e37e43c8800759c`, `bd709799812dea10`, `c000000000000000`, `0840000000000000`, `8031fa182c40c60f` (the fuzz row) | `0x88400000002cc57a` | `0xbe1662bd003ea3cb` |
| `PV(1e300, -1e-12, -1e300, 5, 1)` | `0xc0140000003b5650` | |

Note: in the fuzz row the fifth argument is the tiny negative number `0x8031fa182c40c60f`, which
Excel reads as a nonzero type (payments at the beginning of the period).

## What Excel does

With `factor = (1 + rate)^nper` (here about 1 - 6.5e-10, because nper is about -1e-12 and the
rate about 1e300), the difference `factor - 1` divided by the rate is about -6.5e-310, a
subnormal. Excel's stored quotient is flushed to zero, so the answer is the `fv` term alone,
`-fv / factor`: both rows are `-fv` times 1 + 6.5e-10 or 1 + 6.9e-10. Without the flush the timing
factor (about 1e300) multiplies the subnormal back into range and the payment term swamps the
answer (the fuzz row read -1.3e-9 where Excel has -6.06e-269).

## Source

Commit 6d0ed2cd5 (dc-j9k.741, lane pxl21); test `pv_flushes_a_subnormal_annuity_quotient` in
`crates/calc-func/src/ported/financial_time_value_family.rs`. The same family already flushes at 16
other points (PMT, FV, NPER and RATE measurements of November); open sibling: RATE's subnormal
slope, dc-j9k.97.
