# Excel: a negated NaN spoils multi-threaded calculation (2026-12-21)

Found while chasing a FREQUENCY answer that changed between runs of the same workbook (sweep, layout `d`).
All runs in a session Excel on this PC (Microsoft 365, build 16.0.20625.20232, 16 processors), through
`tools/excel-session/fp-thread-job.ps1`. Each workbook had 14 sheets: the layout's cells, plus one formula at AC1.
Each was calculated 20 times with CalculateFull. Results are in `codex-runs/excel-hangs/fpthreads-1221`.

What was seen:
- `=ROUND(8E+307*2,-308)` does not give #NUM!. It stores a NaN in the cell, bits `0x7ff1ccf385ebc8a0`.
  Other overflows give #NUM!: `=8E+307*2*10`, `=10^309`, `=EXP(710)`, `=FACT(171)`.
- With multi-threaded calculation on (4 threads, or automatic with 16), a cell `=-H3` on that NaN makes other cells
  of the same calculation come out wrong at random. They give 0 or #NUM! now and then, constants included:
  `=1/8`, `=SQRT(2)`, `=SIN(1)`, `=EXP(-1)`, `=2^-3`, `=2^-30`.
  - Cells built from powers of two lose terms. `=1.5*2^-1022-2^-1022` gives -2^-1022, so 2^-1022 came out 0.
  - FREQUENCY gave 0;3;0 for `VSTACK(1+2^-52,G1,G4)` against `{0;1}`, because 2^-52 came out 0.
  - The negation itself gives the NaN back in 16 of 20 recalculations and #NUM! in 4.
- These leave every answer unchanged in 20 of 20 recalculations, even with threading on: the NaN cell alone, `=H3+0`,
  `=H3*1`, `=ABS(H3)`, `=SUM(H3)`, `=H3`, `=(H3>0)*1`, `=1/0`, `=NA()`, `=2^1023*(2-2^-52)`.
- With threading off, every layout gives the same answers in 20 of 20 recalculations.
- A clean workbook calculated afterwards in the same Excel gives correct, stable answers.

What follows:
- The answer service runs every worker single-threaded (`WORKER_MT` in `tools/excel-service/touchstone/broker.py`).
- Any Excel answer recorded on a multi-threaded worker, from a workbook holding a negated NaN, may be wrong.
- DNA Calc does not copy the random answers. What ROUND returns for an overflow, and what unary minus does
  to that value, are questions for single-threaded Excel.

Not yet known:
- Whether a NaN made any other way does the same.
- Whether other machines or Excel builds show it.
- Why single-threaded calculation is immune.

## Single-threaded: the formula written below reaches the one above (2026-12-22, dc-51lkt)

A formula that ends with the floating-point status raised leaves it raised for the formula Excel calculates
next, which in a batch of the answer service is the one written above it. With A1 = ROUND(8E+307*2,-308):

| written in this order | answers |
|---|---|
| `=ROUND(5,0)+0`, `=IF(A1,1,2)` | #NUM!, 2 |
| `=IF(A1,1,2)`, `=ROUND(5,0)+0` | 2, 5 |

So a batch must not hold a formula that ends raised (`=IF(A1,1,2)`, a distribution whose cumulative argument
is A1) below one that is checked (ROUND, SUM, EXP, ERF ...). End each such formula with a checked call inside
IFERROR, as `...+IFERROR(ROUND(5,0)*0,1)` does, or ask it in a batch of its own. A formula with two
different answers in two batches is this until shown otherwise.

ERF's #NUM! for tiny arguments (22 answers of `B20-bonds` and `fx-fn-dt3-13` to `-15`) was a recording of the
multi-threaded kind above: each sheet holds a negated NaN. Asked again single-threaded, all 22 are numbers.
