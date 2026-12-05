# The `bgrat` flush edge: a stored log-gamma in the prefactor, and a sum that stops on itself (lane fbl4, 2026-12-05)

Beads dc-zcdae (landed) and dc-7me49 (what it says about the ordinary arm). Excel 16.0.20625.20142
through Touchstone. Scripts in this folder; row files under `dna-firehorse:~/codex-runs/fbl4/w`.

## What was known

`BETA.DIST(x, a, b, TRUE)` with tiny `b` and x > 0.9465 is the 20-term recurrence sum `w` plus the
asymptotic arm (`bgrat` at first shape a + 20). Below an edge in `b` near 1e4 DBL_MIN Excel answers
`w` alone. dc-65vvn put the edge where `u * S` reaches DBL_MIN (`u` the prefactor, `S` the arm's
corrections `sum(d_k j_k)` started from j = 0), and five bisected edges disagreed with the engine
by 1e-14 on one side each.

## What the edge looks like (`bis.py`, `edge2.py`)

1. 455 edges bisected to adjacent doubles in `b` (27 dyadic x, 24 adjacent x, a = 1/8 .. 7/8, 16
   adjacent a, eight scans of 40 x).
2. The exact `u * |S|` at Excel's edge (60 digits, `edge2.py`) is DBL_MIN plus an offset between
   -256 and +256 units of 2^-1074, uniform. Summing fewer terms does not remove it (the sixth term
   is 5e-14 of `S`).
3. **The edge does not move over 24 adjacent x, then jumps.** Over 1,536 ulps of x it jumped nine
   times, each by 640.4 ulps of `b` = 512.04 units. The step is 512 units at every (x, a) asked
   (x = 0.9505 .. 0.9999, a = 0.1 .. 0.9): an absolute relative grid of 2^-43.
4. 2^-43 is the spacing of doubles in [512, 1024): a stored double near ln(DBL_MIN) = -708 sits
   inside an `exp`. For tiny `b` that is `LN(b)`, which is what GAMMALN(b) is there.
   `c1.py`: all 455 edges straddle a round-to-nearest boundary of `ln b` on the 2^-43 grid (383
   exactly with a correctly rounded log, the other 72 within 0.002 of a step: Excel's own LN).
5. The public gamma density has no such grid: `GAMMA.DIST(z, b, 1, FALSE)` at the same arguments
   is smooth and equals the engine on 80 of 80. The engine's prefactor was `z` times that density.

So the prefactor is `r = exp(b ln z - z - GAMMALN(b))` with the log-gamma stored.

## The stop of the correction sum

With that prefactor 872 of 910 edge rows matched; the other 38 were all at x = 0.999 and 0.9999.
There the engine's `S` was 4.9e-14 low: it had stopped one term early. Its rule was
`|d_k j_k| <= eps * (j + S)`; `j = q / r` is 3.4 at x = 0.999, so the sixth correction, 5e-14 of `S`
but 1.5e-18 of `j + S`, was dropped. Excel has it. Stopping on the corrections alone,
`|d_k j_k| <= eps * |S|`, gives 910 of 910.

## Numbers

| rows | what | before | after |
|---|---|---|---|
| 910 | both sides of the 455 bisected edges, bit for bit | 455 | 910 |
| 2,788 | fbl1's rows within 24 units of an 80-bit boundary (`res_bgt1`) | 2,190 | 2,248 |
| 3,600 | fbl1's 60 shapes x 60 near-boundary x (`res_bgs1`) | 3,254 | 3,271 |
| 4,000 | fbl1's random direct-arm rows | 3,990 | 3,991 |
| 414,395 | 48-function witness bank | 414,377 | 414,379 |

Bank: +4 (BETA.DIST 3, T.DIST.2T cb21-0001, so T.DIST.2T is 5,463 of 5,463), -2 (BETA.DIST
`ax3/evidence/small-shape-components-answers.jsonl` $[1007] and $[1], both 1 ulp). The two lost
rows sit where the seventh correction (7e-19 and 1.6e-19 of the sum, a dozen units of 2^-64) moves
the rounding; they matched by the early stop cancelling the arm's unexplained 80-bit offset. Owner:
dc-7me49.

On the 279 near-boundary rows that the change moves, Excel is on the new side on 174 (`res_bgt1`)
and 89 of 156 (`res_bgs1`): better, not settled. The 80-bit offset of the ordinary arm is still
several units on most rows.

## The same flush in the direct arm, at large `a` (`bisa.py`, `bisb.py`, `bd.py`, `bd2.py`, `reg.py`)

The rule is not special to tiny `b`. `BETA.DIST(0.75, a, 0.5, TRUE)` answers 0 from a = 2427.19 on,
where the value is still 578 DBL_MIN (16 edges in `a`: the last non-zero value is 222 to 257,946
DBL_MIN). There too the corrections scaled by the prefactor are what reaches DBL_MIN.

200 edges bisected in `b` (x = 0.72, 0.75, 0.9, 0.97; a = 2,100 .. 22,800; b in 0.5 .. 0.9), where
one ulp of `b` moves the product by 2.5 units, read Excel's flush quantity to about a unit:

- It is `u * S` with the correction recurrence **started from j = 0**, not from `j = q / r`: the
  two differ by 1.6e-6 to 3e-6 there, and only the first fits (to 1e-13).
- Exact arithmetic on the stored `nu`, `ln x` and `z = -nu ln x` is within 9 units of Excel's edge
  on every row, centred on 0: `z` enters `exp` as the stored double.
- The engine is as close as exact arithmetic (-9 .. +9, 73 of 200 edges on the right pair). **Excel
  is the noisy side**: its flush quantity differs from the exact value on the stored inputs by a
  standard deviation of 2.9 units (2.3 at a = 2,100, 3.5 at a = 22,800).
- Regressed on sixteen candidate rounding residuals, only one stands out: `-b (RN(ln nu) - ln nu)`,
  correlation +0.57, slope 1.4 (b averages 0.7): Excel multiplies `b` by a **stored** `ln(nu)` in
  the correction's prefactor. The rounded `ln z`, `b ln z`, GAMMALN(b), `ln a`, `b ln a`,
  log-gamma differences and the stored sum have none (|r| < 0.16).
- Not it: storing `u`, `S` or `exp(g)` before the product; an all-binary64 correction recurrence;
  TOMS 708's literal `algdiv(b, a) + b ln(nu)` in binary64 (56 to 64 of 200); the prefactor's
  variants. The answers themselves (500 to 50,000 DBL_MIN) match bit for bit on every row on the
  right side of its edge, so the `exp(g)` of the total is not the noisy factor: the correction's
  prefactor is formed separately from the total's.

Open (owner dc-7me49): the program of the correction's prefactor. What is read so far says
`total = w + q exp(g) (...) + u_B S_B` with `u_B` built from stored `GAMMALN(b)`, a stored `z` and
`b` times a stored `ln(nu)`. In the ordinary arm (a = 15 .. 60) an error of one unit of 2^-52 in
`u_B` moves the total by `S / (j + S)`, 1e-3 to 1e-2 of that: 2 to 20 units of 2^-64, the size and
the shape (one-sided per shape, falling with `a` and with x) of fbl1's unexplained offsets.

## Tools

- `bis.py`: parallel bisection of the edge in `b` for a list of (x, a), one Touchstone batch per
  round; `bisa.py`, `bisb.py`: the direct arm's edge in `a` and in `b`.
- `edge2.py`, `hp.py`, `bd.py`, `bd2.py`: the exact flush quantity in 60-digit decimals.
- `c1.py`: do the edges sit on rounding boundaries of `ln b`.
- `reg.py`: Excel's offset against candidate rounding residuals.
- `sc.py`, `scb.py`, `dbgb.py`: score an engine variant on the edge rows and on fbl1's
  near-boundary sets. `probe-hooks.patch.txt` is the scratch switch set used for the search
  (against 9f17a6cd6; not for commit).
