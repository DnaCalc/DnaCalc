# Gamma inverse: the small-shape #NUM! island and the remaining rows (dc-6332.18, dc-6332.18.1)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 through Touchstone against the engine at bb7015377
(calc_func::invoke probe). Scripts and answers (the engine equal on every row) in `gamma-inverse-2026-12-08/`.

## The #NUM! island at small shapes (dc-6332.18.1)

4,000 independent GAMMA.INV calls, shapes 0.001..0.06, scales 0.5, 1, 2, probabilities drawn below the
reported lower edge exp(-a/0.62), across the island, and within 1e-16..1e-2 of 1 (`island.py`): Excel
answered #NUM! 1,570 times and a number 2,430 times; the engine gives the same answer on all 4,000.

Where the engine's #NUM! comes from (a probe with the solver's error exits instrumented, not committed):

- the lower edge is the start selection of the AS 91 power seed, used while 2a < -1.24 ln(p), i.e. for
  p below exp(-a/0.62) (the edge the bead measured to within one binary64 step);
- above it the Wilson-Hilferty start a(1 - v + z sqrt(v))^3, v = 1/(9a), needs a positive base; for
  small a it is not positive until z is large, and that is #NUM! (1,295 of the 1,570);
- near the upper transition the start is valid but a plain Halley step (dc-j9k.157) leaves x > 0, and
  that is #NUM! (275 of the 1,570). Whether a step leaves the domain depends on the iteration path,
  which is why numbers and #NUM! interleave there; no monotone cutoff exists, as the bead found.

## The remaining GAMMA.INV rows (dc-6332.18)

3,000 random calls, shapes 10^-3..10, probabilities 0.001..0.999 (`ginv_scan.py`): no difference. The
one full-bank row left, cb11 GAMMA.INV(0x3fe889f4a2504455, 0x3fc084b11dfcfa99, 1) (Excel ...4be, engine
...4bf), lies on a plateau of the rounded CDF: across 1,280 neighbouring inputs 11 differ by 1, 7 or 14
ulp, and at every one the residual GAMMA.DIST(x) - p is the same at Excel's x and at ours (0 or one ulp
of p), so the two solvers stop at different points of the same plateau.

## Later the same day: the plateau rows are the Intel/AMD x87 class

The calc-func probe built with `--features x87-amd` (hardware arithmetic, the software AMD model for
F2XM1, FYL2X, FPATAN and FPTAN) gives Excel's bits on the cb11 row and all 11 plateau neighbours, while
the 3,000 random and 4,000 island controls stay equal. This host's x87 is Intel and Excel's host is AMD:
one vendor-dependent last bit in an exponential or logarithm moves the Halley path on the flat plateau.
So the remaining GAMMA.INV row is a CPU-class row (dc-ymjf.7), not a solver difference; dc-y8e6r is closed.
