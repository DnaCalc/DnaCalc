# FORECAST.ETS.SEASONALITY: a history longer than its timeline

**Statement.** When the history (values) has more points than the timeline, Excel answers `#N/A`.
It does not answer `#NUM!`.

**Status.** Measured, 22 answers of 22. This contradicts commit 1822694e8 of the same day, which
made DNA Calc answer `#NUM!` on these rows from one fuzz sweep record. Do not publish from that
commit. Open bead: dc-4w7he.

## Repros (Excel 16.0.20625.20142, Touchstone, 2026-12-02, lane fab4)

| Call | Excel | DNA Calc after 1822694e8 |
|---|---|---|
| `FORECAST.ETS.SEASONALITY({10;12;14;16}, 0.75)` | `#N/A` | `#NUM!` |
| `FORECAST.ETS.SEASONALITY({10;12;15;13;16;19;17;20}, 0.25, 1, 1)` | `#N/A` | `#NUM!` |
| `FORECAST.ETS.SEASONALITY({10;12;15;13;16;19;17;20}, 0.75, 2)` | `#N/A` | `#NUM!` |
| three points (`c011bfe1d8177280`, `408226e2ab88ba86`, `4072af3715e0c8b4`) against two (`c0845d5bc1a83094`, `408ad26d5d96ee7e`), with and without a blank third argument | `#N/A` | `#NUM!` |
| `({10;12;14;16}, {1;2;3})`, `({10;12;14;16}, {1;2})`, `({10;12;14;16}, {0.75})` | `#N/A` | first two `#NUM!` by the same arm |
| `({10;12}, {1;2;3;4})` | `#N/A` | `#N/A` |
| `({10;12;14;16}, {1;2;3;4})` | 0 | 0 |
| `FORECAST.ETS(5, {10;12;14;16}, {1;2})`, `FORECAST.ETS(5, {10;12;14;16}, 0.75)` | `#N/A` | |

Each of the first four was asked three times singly, then in serial order, serial order with
input echo, and as a bulk batch: no `#NUM!` in any reply.

## What happened

The fuzz sweep recorded `#NUM!` for five SEASONALITY clusters in one sweep record (00009555).
Lane pxl23 fixed four from the record alone (no Excel on its host); lane pxl25 asked Excel about
the fifth (dc-j9k.756) and found it not reproducible, 8 asks of 8. The four fixed rows fail the
same re-ask. A sweep answer is one reading; a rule needs the row asked again.

## Source

Probe scripts and replies: `~/codex-runs/fab4/probes/p1.py`, `p2.py` on dna-koderbot; rows
`~/codex-runs/fab4/bank-rows/fab4-FORECAST.ETS.SEASONALITY.json`. The 2-4 ulp FORECAST.ETS row is
dc-j9k.751; the family's numeric differences are dc-j9k.61 and dc-j9k.68.
