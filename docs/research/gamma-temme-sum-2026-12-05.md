# The Temme arm of the incomplete gamma: Excel's sum (dc-j9k.743, lane fbl3, 2026-12-05)

Excel 16.0.20625.20142, read through Touchstone. Commit 77f48fe53.

## What Excel computes

For `a > 20` and `0.7 < x/a < 1.3` the regularized incomplete gamma is
`Q = 0.5 ERFC(sqrt(y)) + EXP(-y) / sqrt(2 pi a) * S_a(eta)` (and `P = 0.5 ERFC - ...` for `x <= a`),
with `y = a (u - ln(1+u))`, `u = (x - a)/a`, `eta = +-sqrt(2 y / a)`. That part was known
(dc-ymjf.2.27). The sum is Temme's `S_a(eta)` from "A set of algorithms for the incomplete gamma
functions" (1994), also used by Gil, Segura and Temme (2012):

    b_25 = f_26;  b_24 = f_25
    b_{m-1} = f_m + (m + 1) * b_{m+1} / a          m = 24 .. 1
    S = (((b_24 eta + b_23) eta + ...) eta + b_0) / (1 + b_1 / a)

`f_m` are the Taylor coefficients of `eta / (lambda - 1)` (`f_0 = 1, f_1 = -1/3, f_2 = 1/12, ...`),
each the exact rational rounded to binary64. Every operation is an x87 operation stored to
binary64. The term is `((EXP(-y) * K) / sqrt(a)) * S` with `K = 1/sqrt(2 pi)` rounded, as before.

The engine had the same function as a Horner sum in `1/a` over eleven fitted tables `c_k(eta)`.
Its value agrees with Temme's to an ulp or two of `S`; its rounding does not.

## How it was read

1. Each CHIDIST answer bounds Excel's term from one side. Of 8,431 `x > a` rows 320 differed,
   all needing the term moved by one to three of its own ulps; flat in `x/a` and in `a`.
2. `GAMMADIST(a, a, 1, TRUE) = 0.5 - K / sqrt(a) * t(a)`: no EXP, no ERFC, no `eta`. 6,000 shapes
   (20.5 .. 5000) chosen within two term ulps of a rounding boundary of the engine's own answer:
   512 differed, the same rate at every `a`.
3. For large `a`, `t = -1/3 - 1/(540 a) + ...` rounds correctly under any arrangement, so a flat
   rate ruled out truncation and Horner order.
4. Subsets of the engine's own rounding errors (constant, square root, division, last product,
   `t`): the first four each raise the count of rows inside Excel's bound, `t` lowers it in every
   subset.
5. Distribution of Excel's error against the exact `q * t`: uniform, half-width about
   `0.75 m` term ulps (`m` the term's significand), that is one ulp of `t`: twice a single
   rounding of `t`. A relative error of 2^-53 on a value near 1 gives that: Temme's
   `1 + b_1/a` denominator.
6. Temme's form: 6,000 of 6,000 at `x = a` (engine before: 5,488). With the Horner in `eta`,
   fzg4's 20,000 CHIDIST rows 19,646 -> 19,996, none lost. Temme's own loop with a relative
   stop (`|term/sum| > eps`) matched 1,027 of the first 1,091 `x > a` rows where the Horner
   matched 1,091.

## Not separated

- `((m + 1) * b) / a` against `(m + 1) * (b / a)`: 3,000,000 shapes at `x = a` give the same
  answer under both. No row differs; the engine has the first.
- The number of coefficients (25): the last ones are below an ulp at `a > 20`.

## The rows that were left (dc-ql0vy, dc-t2t9m; commits 23b91de4c, ea92112fb)

Eleven rows of 50,000 stayed 1 to 89 ulps off, and moving `y` by one ulp reproduced eight of them.
The cause was not `z`: `sqrt(y)` and `sqrt(a)` are x87 roots, rounded to 64 bits and then stored,
and in those rows the exact root lies within 0.0003 ulp of a binary64 tie. The same root
normalizes the gamma density (`sqrt(2 pi a)`: 11 of 11 differing GAMMA.DIST density rows), and
`1 - v` everywhere in the incomplete gamma is the x87 `0.5 + (0.5 - v)` with each step stored.
Rows chosen with a switchable engine where each choice changes the answer: 87 of 87 for the x87
form (root of `y` 40, root of `a` 3, complements 44).

After both: CHIDIST 20,000 of 20,000; GAMMADIST over the arm 29,999 of 30,000; GAMMA.DIST density
36,000 of 36,000 and 20,000 of 20,000; cumulative 24,000 of 24,000.

Not separated, no row differs: the root of `2 z` (300,000 rows) and the complement after the lower
continued fraction.

## Still differing

GAMMADIST(17.9258, 20.7052, 1, TRUE), one ulp: Excel's ERFC.PRECISE(0.45290518748150327) is one ulp
above ours. ERF.PRECISE differs on 12 of 20,001 arguments below 0.5. Owner: dc-j9k.6.
