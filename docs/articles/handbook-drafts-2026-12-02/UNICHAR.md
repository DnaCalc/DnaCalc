# UNICHAR: two error codes above U+10FFFF

**Statement.** UNICHAR of a number above 1,114,111 (U+10FFFF) is an error, but which error
depends on the low 16 bits. Below 2^31, a number whose low 16 bits are `FFFE` or `FFFF` (the
pattern of the last two code points of a plane) answers `#N/A`; every other number answers
`#VALUE!`. From 2^31 up the answer is always `#VALUE!`.

**Status.** Measured (25 questions, lane pxl21); rule inferred.

## Repros

| Call | Excel |
|---|---|
| `UNICHAR(536870911.99999988)` (`0x41bffffffffffffe`, truncates to `0x1FFFFFFF`) | `#N/A` |
| `UNICHAR(536870911)`, `UNICHAR(2147483647)`, `UNICHAR(2147483646)` | `#N/A` |
| `UNICHAR(17825790)`, `UNICHAR(17825791)` (`0x10FFFFE`, `0x10FFFFF`) | `#N/A` |
| `UNICHAR(1179646)` (`0x11FFFE`), `UNICHAR(2162686)` (`0x20FFFE`) | `#N/A` |
| `UNICHAR(1114112)` (`0x110000`), `UNICHAR(1179645)` (`0x11FFFD`), `UNICHAR(1179088)`, `UNICHAR(1235968)` | `#VALUE!` |
| `UNICHAR(134217728)`, `UNICHAR(536870912)`, `UNICHAR(2147483645)` | `#VALUE!` |
| `UNICHAR(2147483648)`, `UNICHAR(4294967294)`, `UNICHAR(2147549182)` (2^31 + 65534), `UNICHAR(1e15)` | `#VALUE!` |

## What Excel does

The argument is truncated to an integer. Inside the Unicode range the plane-end code points
(`xxFFFE`, `xxFFFF`) are non-characters and already answer `#N/A`. The rows show that this
non-character test looks only at the low 16 bits and runs before the range test, for any value
that fits a signed 32-bit integer; whatever fails neither test, or does not fit, is `#VALUE!`.

## Source

Commit bb58a6f44 (dc-j9k.746, lane pxl21); test
`unichar_plane_end_pairs_above_the_unicode_range_are_na` in `crates/calc-func/src/ported/text_kernels.rs`.
