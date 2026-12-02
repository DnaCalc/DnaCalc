# FVSCHEDULE: a subnormal running value becomes zero

**Statement.** FVSCHEDULE multiplies the principal by `1 + rate` for each rate in turn. If the
running value becomes subnormal (below 2.2250738585072014e-308 in size) at any step, Excel
replaces it with +0 and every later step multiplies zero. A later large rate cannot bring the
value back.

**Status.** Measured; rule inferred (six rows, all reproduced).

## Repros

| Call | Excel bits | Unflushed product |
|---|---|---|
| `FVSCHEDULE(-2.2250738585072014e-308, {-1e-15, 1e-4, -1e-12, 0, 1e10})` (fuzz row: `8010000000000000`; `bcd203af9ee75616`, `3f1a36e2eb1c432d`, `bd719799812dea11`, `0`, `4202a05f20000000`) | `0x0000000000000000` | `0x8222a0d93207ebb4` |
| `FVSCHEDULE(-2.2250738585072014e-308, {-1e-15, 1e10})` | `0x0000000000000000` | about -2.2e-298 |
| `FVSCHEDULE(2.2250738585072014e-308, {-1e-15, 1e10})` | `0x0000000000000000` | |
| `FVSCHEDULE(4.5e-308, {-0.5, -0.5, 1e10})` | `0x0000000000000000` | |
| `FVSCHEDULE(-2.2250738585072014e-308, {1e10})` | `0x8222a05f20080000` | same (no subnormal step) |
| `FVSCHEDULE(4.5e-308, {-0.5, 1e10})` | `0x0222d5c9ea64e4d2` | same (2.25e-308 is still normal) |

The zero is +0 whatever the sign of the principal.

## What Excel does

`value = principal; for each rate: value = st(value * st(1 + rate)); if value is subnormal, value = +0`.
Each product is formed in an extended register and stored as a double; the flush is on the stored
double. The last two rows bracket the edge: 2.25e-308 is above the smallest normal double and
survives.

PRODUCT does the same (asked by fab4, 2026-12-02): `PRODUCT(2.2250738585072014e-308, 0.5, 1e10)`
and `PRODUCT(1e-200, 1e-200, 1e300)` are 0, while `PRODUCT(4.5e-308, 0.5, 1e10)` is 2.25e-298.

## Source

Commit a42284d57 (dc-j9k.744, lane pxl21); test `fvschedule_flushes_a_subnormal_running_product` in
`crates/calc-func/src/ported/financial_time_value_family.rs`. DNA Calc was not run on the PRODUCT
rows (owner dc-c9jbu).
