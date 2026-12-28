# Apple's mathematics library, measured

DNA Calc never takes a value from it. But Excel for Mac does, and a program on a Mac that calls `sin` does. This is what it
answers, so that a setting for Excel for Mac can be made later.

The workflow `mac-numerics`, part `probe`, asked each system's library the same 28 times 40,000 questions on 28 December 2026.
`library.py` calculated the right answer with 200 bits and rounded it once. The table gives the share of answers that are
another number, and in brackets how far the furthest is, in ULP (1 ULP is the gap between a number and the next one). The
samples are spread evenly over the exponents, so an everyday mix of arguments gives other shares.

M: macOS 26 on an M processor. Rosetta: the Intel half of the library, on the same Mac. macOS 15 gives the same bits as 26 in
every answer of both. Intel Mac: macOS 26 on a Core i7-8700B. Windows: Windows Server 2025. Linux: Ubuntu 24.04 (glibc 2.39).

| Function | M | Rosetta | Intel Mac | Windows | Linux |
|---|---:|---:|---:|---:|---:|
| sin | 2.71% (1) | 12.91% (2) | 12.47% (2) | 2.17% (1) | 0.12% (1) |
| cos | 2.79% (1) | 13.41% (2) | 12.75% (2) | 2.16% (1) | 0.09% (1) |
| tan | 36.74% (2) | 40.12% (3) | 39.91% (3) | 2.94% (1) | 0.15% (1) |
| asin | 2.46% (1) | 2.52% (1) | 2.46% (1) | 10.24% (1) | 0.08% (1) |
| acos | 12.70% (1) | 12.70% (1) | 12.70% (1) | 4.02% (1) | 0.01% (1) |
| atan | 1.31% (1) | 1.33% (1) | 1.31% (1) | 0.87% (1) | 0.04% (1) |
| sinh | 0.09% (1) | 0.12% (1) | 0.12% (1) | 2.70% (1) | 19.71% (2) |
| cosh | 0.09% (1) | 0.56% (1) | 0.56% (1) | 2.87% (1) | 4.52% (1) |
| tanh | 0.10% (1) | 0.09% (1) | 0.09% (1) | 0.98% (1) | 25.20% (2) |
| asinh by the C library | 22.62% (1) | 22.62% (1) | 23.34% (2) | 12.55% (2) | 22.18% (1) |
| acosh by the C library | 23.24% (2) | 23.24% (2) | 24.55% (2) | 12.63% (2) | 22.48% (2) |
| atanh by the C library | 12.16% (2) | 12.15% (2) | 13.26% (2) | 18.91% (2) | 12.56% (1) |
| exp | 0.14% (1) | 0.17% (1) | 0.17% (1) | 0.31% (1) | 0.07% (1) |
| exp2 | 0.18% (1) | 0.13% (1) | 0.13% (1) | 0.03% (1) | 0.05% (1) |
| expm1 | 1.06% (1) | 0.08% (1) | 0.08% (1) | 26.22% (2) | 3.00% (1) |
| log | 0 | 0 | 0 | 0 | 0 |
| log near 1 | 0.01% (1) | 0.01% (1) | 0.01% (1) | 0.10% (1) | 0.02% (1) |
| log2 | 0 | 0 | 0 | 0.00% (1) | 0 |
| log10 | 0 | 0 | 0.00% (1) | 0 | 0.24% (1) |
| log1p | 0.02% (1) | 0.03% (1) | 1.36% (1) | 3.48% (1) | 1.28% (1) |
| cbrt | 8.17% (1) | 8.17% (1) | 8.17% (1) | 28.75% (2) | 0 |
| tgamma | 4.71% (1) | 4.95% (1) | 4.71% (1) | 44.73% (9) | 30.67% (4) |
| lgamma | 29.09% (3) | 34.90% (3) | 29.09% (3) | 34.38% (3) | 33.63% (2) |
| erf | 54.40% (4) | 54.40% (4) | 54.40% (4) | 44.95% (3) | 9.46% (1) |
| pow | 0.12% (1) | 0.17% (1) | 0.12% (1) | 0.06% (1) | 0.09% (1) |
| atan2 | 0.31% (1) | 1.64% (1) | 1.64% (1) | 0.15% (1) | 0.03% (1) |
| hypot | 13.54% (1) | 13.54% (1) | 12.39% (1) | 13.54% (1) | 0.11% (1) |
| erfc | 17.20% (5) | 17.17% (5) | 17.17% (5) | 14.61% (4) | 9.75% (2) |

`apple-library.tsv` has up to eight examples for each function, as bits, those with the shortest arguments first among the
furthest.

## What stands out

- **The two halves are different programs.** The M half and the Intel half give another number for 14% of sines, 14% of
  cosines, 13% of tangents, and less than 1.5% of the others here except `lgamma` (20%).
- **The Intel half depends on the processor.** Rosetta and the Intel Mac differ in 3% of sines and tangents, 4% of `hypot` and
  others, on the same macOS 26. The Core i7 has a fused multiply-add; Rosetta calls itself an older Intel processor.
- **The tangent is the weakest of the everyday ones**: 25% wrong for tiny arguments, 40% from 2 upwards, up to 2 ULP on an M
  processor and 3 on Intel. `tan(1)` is `0x3ff8eb245cbee3a5`, 1 ULP low.
- **Sine and cosine** are right below about 1/16. From 2 upwards the M half misses 4%, the Intel half 17%, and above a million
  27%.
- **The logarithm** missed none of 40,000. It is not always right, though: it rounds wrongly when the true value lies within
  about 1/2500 ULP of the middle between two numbers. 14 answers of Excel for Mac show it (below).
- `erf` misses more than half and `erfc` one in six, by up to 5 ULP; `hypot` misses one in seven.

## Excel for Mac, explained

Excel for Mac 16.118.1 calculates **with the formulas of Excel for Windows, each step rounded once to 64 bits, and Apple's
library in the place of the x87 instructions**. This holds for all 347 answers we have of nine functions
(`../mac-batch/excel-for-mac.tsv`), native and under Rosetta:

| | Formula | The same bits |
|---|---|---|
| SIN COS TAN ATAN LN EXP | Apple's function | 281 of 281 |
| ASIN | `t = 1-x`, `atan(x / sqrt(t*(2-t)))` | 17 of 17 |
| ACOS | `pi/2 - ASIN(x)` | 17 of 17 |
| ACOTH | below 3.69662725 `log((x+1)/(x-1)) / 2`, from there the series `1/x + 1/(3x^3) + 1/(5x^5) + ...` until a term changes nothing | 32 of 32 |

The formulas are those of `crates/calc-func/src/ported/asin.rs`, `acos.rs` and `acoth.rs`. So an "Excel for Mac" setting would
be our own functions with arithmetic that rounds once, and Apple's functions: native ones for a native Excel, the Intel half's
for an Excel under Rosetta. The statistical and financial functions have not been compared this way yet.
