# ERF below 0.5: the low bits of the rational's higher coefficients (lane fbl4, 2026-12-05)

Bead dc-j9k.6. Excel 16.0.20625.20142 through Touchstone. C tools in this folder (`emu.h` is the
rational on the host's x87: every product and sum `(double)((long double)a op b)`); row files under
`dna-firehorse:~/codex-runs/fbl4/w/erf`.

## Where the function stood

Fresh random rows before this work: ERFC.PRECISE 12,000 of 12,000 in (0.5, 4) and 8,000 of 8,000
in (4, 26.5); ERF.PRECISE 6,000 of 6,000 in (0.5, 4); ERF.PRECISE in (0.2, 0.5) 11,994 of 12,000.
Only the (4, 5) rational below 0.5 misses, by 1 or 2 ulp, more often towards 0.5.

## The shape is right; the coefficients were not

- Raced on 40,000 answers: an unstored square, an unstored `x N`, the other orders of the final
  product and quotient lose 6,000 to 17,000 rows. Single-rounded binary64 in place of the
  double-rounded x87 operation, stage by stage, changes at most 13 rows either way: these rows
  cannot tell the two apart, and nothing here contradicts the stored-x87 reading.
- Random rows see a wrong low bit once in thousands. `gen.c` instead keeps the arguments at which
  a small change of some coefficient changes the answer (they sit beside a rounding boundary of a
  Horner stage): 1.7% of random arguments, and Excel disagreed with the engine on 3.3% of them
  (19% of the set aimed at the quadratic terms, `gen2.c`).
- A coordinate search and a random local search over +-hundreds of ulps stalled at 98.6% whatever
  the start, with a leftover that changed sign twice in `t`. That was not a missing term (a free
  N5 or D6 fitted to 1e-16) and not a store. Single-coefficient scans by band of `t` (`scan1.c`,
  `pref.c`) showed it: the best offset of N2 **drifts with t**, +4 below t = 0.02, +2 at 0.045,
  0 at 0.075, -1 above 0.1. An integer that drifts is the next coefficient's error seen through
  `t`: the slope gives N3 about -2,000 ulp and its curvature N4 about +40,000, far outside the
  search's reach. Started there, the search went from 57,123 to 62,153 of 62,833 at once.
- Then rows on which the surviving sets disagree (`gen3.c`), asked and added: 109,673 rows.

## Result

Against the earlier reading: N2 +5 ulp, N3 -2,264, N4 +50,234; D2 +1, D3 -103, D4 +5,167,
D5 -33,338.

| rows | what | before | after |
|---|---|---|---|
| 60,000 | fresh random arguments in (0.02, 0.5), not used in the search | 59,971 | 59,996 |
| 12,000 | random arguments in (0.2, 0.5) | 11,994 | 11,998 |
| 12 | fbl3's differing rows | 0 | 11 |
| 616,135 | witness bank rows of ERF.PRECISE with 0 < x < 0.5 | 616,134 | 616,135 |
| 109,673 | boundary rows used in the search | 95,943 | 106,960 |
| 980,056 | witness bank, 30 functions that reach ERF | 980,040 | 980,042 |

## Open

2.5% of the boundary rows still differ (4 of 60,000 random ones). The numerator settles (three
searches agree on N2, N3 to 5 ulp, N4 to 200); D3, D4 and D5 move together (-96 .. -103, 4,131 ..
5,167, -33,000 .. +33,000) along a direction these answers constrain weakly. Next: rows chosen
for D alone (arguments where the stored D is beside a boundary and the stored N is not), then the
same drift reading on D3's best offset against `t`.
