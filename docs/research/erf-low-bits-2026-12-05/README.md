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

## 2026-12-11: the denominator's ties (lane cbn1)

With fbl4's set, 164,518 of the 173,674 boundary and random rows matched (the 3,997 recorded
differences were all of these rows). `ties.c` asks, for every row with an exact binary64 tie at some
Horner stage in our arithmetic, which way Excel went. At every N stage Excel rounds half to even as
we do (N's last sum: 74 of 25,968 the other way). At D's last three sums it took the other side in
19%, 10% and 7.5% of tie rows, in both directions, and the d1-sum rate ran smoothly with x: about
half below x = 0.11, 1.7% at 0.20, 20-25% at 0.25-0.34, 3.5% at 0.40, 12% at 0.48. Flipping the
product that feeds a tied sum almost never reproduced Excel.

Same inputs round the same way, so Excel's d2-stage value `D2 + D3 t + D4 t^2 + D5 t^3` differs from
ours: by a whole ulp at t = 0 (a sure flip downstream, so half the ties go the other way) and by
nothing near t = 0.04 and 0.16. A cubic in t with those roots needs D2 one ulp up and D3..D5 moved
together by hundreds, tens of thousands and millions of ulp: a direction no single-coefficient
search or small random step reaches. `cubic.c` scans the roots of that cubic with D2 +1 ulp; the
best (0.043, 0.160, 0.225), refined one coefficient at a time, is D2 +1, D3 -272, D4 +35,374,
D5 -2,645,995 and N4 -6 against fbl4's set:

| rows | what | before | after |
|---|---|---|---|
| 173,674 | boundary rows of fbl4's four sets and the 4 extra rows | 164,518 | 173,554 |
| 3,997 | recorded differences (fnb, 2026-12-10) | 0 | 3,973 |
| 60,000 | fresh random arguments in (0.02, 0.5), not used | 59,996 | 60,000 |
| 12,000 | random arguments in (0.2, 0.5), not used | 11,998 | 12,000 |
| 616,135 | witness bank rows of ERF.PRECISE with 0 < x < 0.5 | 616,135 | 616,135 |

After the move, ties agree at every stage but a few dozen. Tried and worse on the way: FMA or
unrounded products in D, D kept extended, Estrin, even/odd split, powers, Horner in x, monic D times
d5, a reciprocal of D, a degree-6 D term, 80-bit constants (+973 rows only).

## 2026-12-11, later: the upper band (lane cbn1)

The 96 boundary rows still missed (fbl4's set less the 72,000 random rows: 169,578 of 169,674) sat in
x = 0.18 .. 0.50, 79 of them with Excel 1 or 2 ulp above us, and each was reproduced by flipping one
of D's late sums (the last alone: 85). A single coefficient cannot move them (D5 alone: the score
falls on both sides). `poly.c` searches with moves that add a polynomial in t, with random roots, to
a Horner tail of N or D. Three seeds reached all 169,674 rows at the same point: N3 -1 ulp, N4 +43,
D4 -56 (or -57), D5 +7,957 against the set above (offsets against `emu.h`: 0 0 5 -2265 50271, 0 0 2
-375 40485 -2671376). D5 is free over 52 ulp there; the committed value is the middle of that band.

| rows | what | before | after |
|---|---|---|---|
| 169,674 | fbl4's boundary rows with the recorded ones | 169,578 | 169,674 |
| 72,000 | fresh random arguments in (0.02, 0.5), not used in the search | 72,000 | 72,000 |
| 616,135 | witness bank rows of ERF.PRECISE with 0 < x < 0.5 | 616,135 | 616,135 |
| 3,997 | recorded differences (fnb, 2026-12-10), matching | 3,973 | 3,997 |

## 2026-12-22: the denominator solved, not searched (lane dist1, dc-51lkt)

70 later questions (sweep280 `fx-fn-dt3-3`) sat where the table above was weakest: 30 were one bit wrong.
A search by match count could not say whether a better table existed. This does:

- With the numerator known, one answer of Excel bounds the stored D(t). Every operation is stored and is
  monotone in the one before, so the bounds go back exactly, through each stored sum and product, to
  bounds on the stored tail `h3 = D3 + D4 t + D5 t^2` (`iv.h`, `h3.cpp`).
- For a given D2 the tail is a parabola between those bounds: a linear program (`lp.py`). D2 one ulp up or down
  misses by hundreds of ulp; at D2 as committed there is room. `box.py` gives the ranges of D3, D4, D5
  that remain: D3 only as committed.
- Every D4 and D5 in the range (51 by 4,801) evaluated exactly on the 169,747 recorded rows (`enum.cpp`): two
  survive, D4 -1 with D5 +165 or +166 ulp. With either, N2 +-1, N3 +-400 and N4 +-9,000 leave only the
  committed numerator (`enumn.cpp`).
- Predictions were saved before Excel was asked (`gen.cpp`): 11,347 of 11,347 agree (ERF.PRECISE, Excel
  16.0.20625.20232). 3 of them part the two survivors and all three choose +165; 12 part the old table from
  the new; 11,332 change with one ulp in N2, N3, D2 or D3.

| rows | what | before | after |
|---|---|---|---|
| 169,677 | recorded ERF.PRECISE rows of the earlier lanes | 169,677 | 169,677 |
| 70 | `fx-fn-dt3-3` | 40 | 70 |
| 11,347 | fresh, predicted first | 11,335 | 11,347 |

N0, N1, D0 and D1 were taken as committed; one ulp in any of them loses 1,800 to 10,100 of the fresh rows
and the 70. No published table with these coefficients was found, so their origin stays open; their
values do not.

The upper tables were tested the same way, by fresh ERFC.PRECISE arguments at which one ulp in one
coefficient changes the answer, 150 for each neighbour that any argument tells apart: 9,600 of 9,600. Above 4
the neighbours of N0, N1, N2, D0, D1, D2 and D4, and one side of N3 and D3, change no answer.
