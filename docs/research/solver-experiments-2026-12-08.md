# Answer 11 solver experiments: Excel against the frozen predictions (dc-6332.6)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 (AMD Ryzen 7 4800H) through Touchstone; the engine at
bb7015377 through a calc-func example probe (calc_func::invoke, Fast mode, 1900 dates), the same call
the witness judge makes. Inputs are the "ready" rows of
`docs/architecture/review-2026-11/pro/harvest/11-harvest.md` section 3, whose predictions were frozen and
committed on 2026-11-10, before this ask. Script `solver-experiments-2026-12-08/solvers.py`, every call
with both answers in `answers.json.gz`.

549 calls: YIELD 61, IRR 214, BINOM.INV 17, CRITBINOM 17, CUMIPMT 10, CUMPRINC 10, DURATION 8,
MDURATION 8, PRICE 204. The engine gives Excel's answer on all 545 calls Excel read. The other 4 pass
the least subnormal as BINOM.INV/CRITBINOM probability or alpha; the cell transport stores it as 0
(answer "input-changed"), so Excel answered nothing (the engine refuses those subnormals, dc-0nrwp).

| Experiment | Frozen hypotheses | Excel | Survives |
|---|---|---|---|
| Y1-a | Y0 `...97d`/`...9b6`; Y1 = Y2 `...97e`/`...9b7` | `3fa999999999997e`, `3fa99999999999b7` | Y1/Y2; Y0 refuted |
| Y1-d | rate only via stored coupon (pairs identical); Y2 `...26e978ed/ee`, `...fb/fc`, `...e0/e1` | `...fb`, `...ed`, `...e0` at rate `...999`; `...fc`, `...ee`, `...e1` at `...99a` | Y2; the stored-coupon-only hypothesis refuted |
| Y2, Y3, Y4, Y6-b | seed and stop units, scale invariance | engine equal on all 53 | the engine's landed seed and stop (no separate frozen bits to score) |
| I1 | stored v only (equal within v0 groups) | engine equal on all 195 | engine model |
| I2 | P residual `3ff0000000000000` both; vP extra update when scaled | `3ff0000000000000` both | P residual; vP refuted |
| I3 | initial residual 0; OR ~0.59952; AND `3feffffffffffffc` | `3ff0000000000000` | none of the three; today's engine gives `3ff0000000000000` |
| I4 | cap 200: `...ced96e76`, `...27f72226`, `...f5453100`; cap 20: #NUM! | `3feffffeced96e9a`, `3fefffff27f72242`, `3feffffef50350ba` at all three scales | neither frozen value; no cap error; today's engine matches |
| I5-a | signed seed (next point -61.75 vs 63.25); 2026-11 engine `...ffcc` / `3cd8000000000000` | `3fefffffffffffc8`, `3cd8000000000000` | different roots kept; today's engine matches |
| I5-b | unrestricted integer power (-3 at g = -3); positivity guard (error) | #VALUE! for g <= -1, `3ff0000000000000` at nextup(-1) | positivity guard, as #VALUE! |
| Q1-a | leading rule 1,1,0,3,3,3; complemented tail 2 on the last two | 1,1,0,3,3,3 (both names) | leading rule |
| Q1-b | at (1, .5, BINOM.DIST(0,1,.5,TRUE) = .5): strict zero 1; uniform inclusive 0 | 1 | strict zero |
| Q2-dom | validation before truncation: #NUM! at -0.5 | #NUM! at -0.5; 0 at trials 0; #NUM! at alpha 0 or 1 and p 0 or 1 | validation before truncation |
| L3 | coefficient first vs payment after (type 1) | engine equal on 20 | engine model |
| F1 | `S(off+(n-1))` `...aaa`/`...554`; `S(n-S(A/E))` `...aac`/`...554`; `S(S(off+n)-1)` `...aaa`/`...556` | `3feaaaaaaaaaaaaa`, `3ffd555555555556` (DURATION and MDURATION) | `S(S(off+n)-1)` |
| D5, F2, F3, F4 | binade at n = 4, 8, 16; discount intervals; stored base; fractional reuse | engine equal on all 216 | engine model |

Not asked: Y1-b, Y1-c, Y5, Y6-c, Y6-d and Q2 need inputs chosen first; I5-c needs the d17/d19 cash
flows, which the harvest does not list; L1 was dropped by the harvest; L2 needs the bank row's nper.
They stay with dc-6332.13. Full bank on the same day: YIELD 9569/9569, IRR 10458/10458, BINOM.INV
2468/2468, CUMIPMT 4421/4421, CUMPRINC 3569/3569, DURATION 8420/8420, MDURATION 1781/1781, PRICE
9529/9529, XIRR 3255/3255, RATE 16095/16097 (dc-wyq8j).
