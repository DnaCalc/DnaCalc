# GEOMEAN: when the product leaves the double range

**Statement.** GEOMEAN multiplies its arguments and takes the n-th root. When a running product
overflows or goes subnormal, Excel does not fall back to a mean of logarithms: it keeps the product
in an extended register (64-bit significand, 15-bit exponent), takes out a power of two, and roots
what is left by the ordinary route. The answers differ from `EXP(AVERAGE(LN(x)))` in the last bit,
and by thousands of ulps when an intermediate product was subnormal.

**Status.** Measured on 29 rows; rule inferred, 28 of 29 reproduced; one row open (dc-84ix7).

## Repros (argument bits in order, Excel's answer bits)

| Arguments | Excel | Mean of logs, stored | Logs in registers |
|---|---|---|---|
| 0.5, 2^52, 2^53, MAX (`3fe0…`, `4330…`, `4340…`, `7fefffffffffffff`) | `0x5190000000000000` (2^282 exactly) | `0x518fffffffffff7f` (129 ulp) | exact |
| MAX, MAX, 1.5 | `0x6a9d12ed0af1a27e` | | `…a27f` |
| MAX, 2, 0.25 | `0x553fffffffffffff` | | `0x5540000000000000` |
| `0010000000000000`, `3ee4f8b588e368f1`, `40f86a0000000000` (DBL_MIN, 1e-5, 100000.0) | `0x2aa428a2f98d728b` | | `0x2aa428a2f98da2f2` (12,391 ulp) |
| `1fc1297872d9cbb5` twice, `3f50624dd2f1a9fc`, `4202a05f20000000` | `0x30349750492824f2` | | `0x3034975049287027` (19,253 ulp) |
| MAX x3, 1e-200 x3 | `0x4b2bff2ee48e0530` | | DNA Calc now `…052f` (open) |

## What Excel does

1. Multiply the values left to right, storing each product as a double. If every stored product
   is a normal number, root the stored product (the ordinary route).
2. Otherwise (any step infinite or subnormal, even if a later factor brings the product back into
   range) redo the product in extended precision, where it neither overflows nor loses bits.
   Let `e` be its binary exponent and `q = trunc(e / n)`. Scale the product by `2^(-q n)`, store it
   as a double, take the root as in step 1, and scale the answer by `2^q`.

The test for the second route is on every step, not on the final product: the third and fourth
rows above have a finite, normal final product and still take it. That is why a subnormal
intermediate costs thousands of ulps in a model that only checks the end.

## Source

Commits 712a52db5 (dc-j9k.728, lane sk21: the fuzz row, logs in registers) and 22a7956e8 (dc-7zp9k,
lane sk22: 37 shapes asked, extended-product route; 22 -> 28 of 29 rows; GEOMEAN bank 1,225 of
1,225 unchanged). Tests `geomean_overflowing_product_stays_in_extended_registers` and
`geomean_non_normal_product_reduces_the_extended_product_before_the_root` in
`crates/calc-func/tests/f1_stats.rs`. Rows: `~/codex-runs/sk22/bank-rows/dc-7zp9k-GEOMEAN.json` on
dna-koderbot (7 rows). Four probe rows with subnormal arguments were not comparable: Excel reads a
subnormal cell value as 0. Open: the last row above, dc-84ix7; a separate 2-4 ulp fuzz row,
dc-j9k.729.
