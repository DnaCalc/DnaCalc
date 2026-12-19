# Excel answers other formulas wrongly after a LAMBDA recursion reaches its budget

**Status: provisional.** Reproduced on six new Excel processes on 2026-12-19; the mechanism is not
known. Beads: dc-2g7y8 (the finding), dc-c6431 (how the answer service guards against it).

**Statement.** When a recursive LAMBDA reaches Excel's recursion budget, the call answers `#NUM!`,
as expected. But the same Excel process then answers some unrelated formulas wrongly, in new
workbooks too, until the process is replaced. The state builds up over several such recursions.

## Excel and machine

- Microsoft Excel for Windows (Microsoft 365), version 16.0, build 20625. The EXCEL.EXE file version
  on 2026-12-19 is 16.0.20625.20232. Each capture's provenance records version 16.0 and build 20625.
- Windows NT 10.0.26300, 64-bit, on an AMD Ryzen 7 4800H (AMD64 Family 23 Model 96).
- Culture en-ZA, decimal separator `.`, grouping `,`, UseSystemSeparators off.
- Excel driven through automation by the session host (`tools/excel-session`): one Excel process,
  manual calculation, multi-threaded calculation left at Excel's setting. Each case is built in a
  new one-sheet workbook, calculated, read and closed.
- The wrong answers seen earlier in the shared answer service came from the Touchstone broker's
  workers, which are automation Excels of the same build.

## What goes wrong

After the trigger, in the same Excel process:

- LOOKUP whose result vector is INDIRECT of an array of addresses answers `#NUM!`. For example,
  `=LOOKUP(3,{1;3;5},INDIRECT({"B1";"B2";"B4"}))` with B1, B2, B4 = 11, 22, 44 answers 22 before and
  `#NUM!` after.
- MEDIAN, SMALL and AGGREGATE(12, ...) over some inputs are not calculated. After Calculate the
  cell's CalculationState stays xlPending (2), and the cell reads `#NUM!`.

In the answer service and in a session Excel (below), DAVERAGE, LARGE and TEXT with fraction
formats were also skewed. Which formulas are hit differs from one Excel process to another.

## Reproduction (2026-12-19, 01:15-01:25 SAST)

Each run used a new Excel process. It asked a probe set P (13 formulas, each in its own new
workbook), then one trigger set T, then P again. The sets and answers are in
[excel-lambda-damage-2026-12-19/](excel-lambda-damage-2026-12-19/) (format `dnacalc-cell-context/1`;
P*n*-before, T*n*, P*n*-after).

The probe set, with the answers of a clean Excel:

| # | Probe | Clean answer |
|---|---|---|
| 0 | `=LOOKUP(3,{1;3;5},INDIRECT({"B1";"B2";"B4"}))` (B1:B5 = 11, 22, 33, 44, 55) | 22 |
| 1 | `=LOOKUP(3,{1;3;5},INDIRECT({"B5";"B3";"B1"}))` | 33 |
| 2 | `=LOOKUP(2,{1;2;3;4},INDIRECT({"B1";"B2";"B3";"B4"}))` | 22 |
| 3 | `=DAVERAGE(A1:D7,1,F1:G4)` (a fuzzer database with `=#REF!` in A3) | `#REF!` |
| 4 | `=TEXT(4435/88-2*2^-47,"# ?/44")` | `50 17/44` |
| 5 | `=TEXT(15713/8-2*2^-42,"# ?/4")` | `1964    ` |
| 6 | `=1+1` | 2 |
| 7 | `=N(C5)*2^1022` (C5 a subnormal) | 0.03125 |
| 8 | `=N(C6)*2^1022` | -0.03125 |
| 9 | `=MEDIAN(5,B1,B1)` (B1 = `=ROUND(8E+307*2,-308)`, the value past the largest number) | that value (bits 7ff1ccf385ebc8a0) |
| 10 | `=SMALL(VSTACK(1,B1,B1,B1),2)` | the same |
| 11 | `=AGGREGATE(12,6,C1:C3)` | 30000 |
| 12 | `=MEDIAN(D1:D4)` | 10000.25 |

Before every trigger, probes 0-6 and 9-12 gave the clean answers, in all six runs. After the trigger:

| Run | Trigger | Recursions that hit the budget | Probes changed afterwards |
|---|---|---:|---|
| 1 | REC2: 9 formulas. `f(f,4000)` and `f(f,5000)` with `f = LAMBDA(g,n,IF(n<=0,0,1+g(g,n-1)))`, inside IFERROR, ISERROR, IF(FALSE, ...), CHOOSE, SWITCH and ERROR.TYPE | 5 | 0, 1, 2 `#NUM!`; 9, 10, 11, 12 not calculated |
| 2 | REC1: 7 small recursions written with IF, CHOOSE, SWITCH, IFS and IFERROR, then two LOOKUPs | 3 (the SWITCH and IFS forms) | 0, 1, 2 `#NUM!`; 9, 12 not calculated. The set's own two LOOKUPs, asked after the recursions, were already `#NUM!` |
| 3 | MISC1: 10 factorials `f(f,3)` written with SWITCH, IF, IFS and CHOOSE | 5 (the SWITCH and IFS forms) | 0, 1 `#NUM!`; 10, 12 not calculated |
| 4 | `=LET(f,LAMBDA(g,n,SWITCH(n,0,1,n*g(g,n-1))),f(f,3))` once | 1 | 9, 11, 12 not calculated |
| 5 | `=LET(f,LAMBDA(g,n,IFS(n<=0,1,TRUE,n*g(g,n-1))),f(f,3))` once | 1 | 0, 1, 2 `#NUM!`; 9, 12 not calculated |
| 6a | `=LET(f,LAMBDA(g,n,IF(n<=0,0,1+g(g,n-1))),f(f,5000))` once | 1 | none |
| 6b | the same four more times (five in all) | 5 | 0, 1, 2 `#NUM!`; 9, 11, 12 not calculated |

Probes 3-6 never changed in these runs. Each trigger formula answered in under 0.03 s; nothing timed
out or was cut off.

**Probes 7 and 8 are not markers.** N(C5)\*2^1022 and N(C6)\*2^1022 came back not calculated on three
of the six new Excels before any trigger (runs 2, 3 and 5), and after the trigger on others. They
change without any LAMBDA, so they are left out of the table. This corrects the bead dc-2g7y8, which
counted `N(C5)*2^1022` among the skewed answers; that one may come from this flicker instead.

## The budget itself (a clean Excel, same build)

The depths and the cost model are in [the LAMBDA draft](../articles/handbook-drafts-2026-12-02/LAMBDA.md):
a budget of 16,382 units, so a LET-bound LAMBDA passed itself answers at `f(f,4094)` and `#NUM!`
at `f(f,4095)`. From the trigger sets above:

- `IFERROR(f(f,5000),7)`, `ISERROR(f(f,5000))`, `IFERROR(f(f,5000),f(f,10))` and
  `ERROR.TYPE(f(f,5000))` all answer `#NUM!`. These functions do not see the budget's `#NUM!` as an
  error value they can handle.
- `IF(FALSE,f(f,5000),3)` answers 3, and `CHOOSE(1,5,f(f,5000))` answers 5, each in under 1 ms: the
  branch not taken is not evaluated.
- `SWITCH(1,1,5,f(f,5000))` answers `#NUM!`: SWITCH evaluated a value it did not choose. In the same
  way the SWITCH and IFS forms of a factorial answer `#NUM!` (their recursion never stops), and the IF
  and CHOOSE forms answer 6.

These are Excel's ordinary answers, which DNA Calc must match. (Ours: to check; the sweep's
`functions-ifs-switch-lambda` cell context covers some of them.)

## Earlier evidence (2026-12-16 to 2026-12-18)

- **Answer service, worker w2, 2026-12-18.** The sweep sent five runaway recursions through the
  shared service, all on w2. A DAVERAGE question from the fuzzer answered `#NUM!` at 16:43:39Z,
  4.7 minutes after a runaway on the same Excel process. Asked again after w2's next restart, the
  same question answered `#REF!`, which a clean Excel and DNA Calc also give.
- **The sweep's session Excel, 2026-12-18.** After its runaway recursions, one session Excel skewed
  LOOKUP over INDIRECT, MEDIAN, SMALL, LARGE, AGGREGATE and TEXT fractions. 58 TEXT fraction answers
  read `#VALUE!` there; a clean Excel answers them with fractions.
- **Answer service, 2026-12-16.** In a window after one runaway (w2, 22:54:36-23:07:42Z), all 1378
  answers asked again on a clean Excel agreed. That runaway left nothing visible.
- **Clean session Excel, 2026-12-19 00:50.** One `IFERROR(f(f,5000),7)` changed none of the LOOKUP,
  MEDIAN, AGGREGATE or DAVERAGE probes. This fits run 6a.

## Reading (inferred)

- The state belongs to the Excel process, not the workbook: the probes ran in new workbooks, after
  the trigger's workbook was closed.
- It builds up. One bounded recursion at 5000 changed nothing visible, and five did. But a single
  SWITCH or IFS recursion that never stops did as much as five IF ones, so the number of times the
  budget is reached does not explain it alone.
- Only a new Excel process has been seen to clear it.

## Open questions

1. Does a batch with no LAMBDA in it leave the same state? If so, the service's guard below is
   wrong.
2. What is the smallest trigger? How many IF recursions at 5000 are needed? Does `f(f,4095)`, one
   step past the budget, count like `f(f,5000)`? Does a recursion that stays inside the budget
   leave anything?
3. Does it depend on multi-threaded calculation? Repeat with MultiThreadedCalculation off.
4. Does anything short of a new process clear it, such as CalculateFullRebuild or closing every
   workbook?
5. Which other formulas does it hit? Widen P with LARGE, PERCENTILE, QUARTILE, RANK, XLOOKUP, INDEX
   and MATCH over INDIRECT, the D-functions and more TEXT formats.
6. Does it happen in other Excel builds and channels?
7. Whether to report it to Microsoft is the owner's decision (an outside post).

## What we do meanwhile

- The Touchstone broker (dc-c6431, 2026-12-19) runs a sheet case whose formulas, cells or defined
  names contain LAMBDA in a batch of its own. That worker then gets a new Excel before it takes more
  work, and the broker logs the event `lambda-recycle`. Such answers are also kept out of the broker's
  fresh-Excel sample and reversed-order checks.
- The sweep's `ask1.sh` refuses self-passing LAMBDAs on the shared service. Answers kept from an
  Excel process after a runaway are asked again on a clean Excel before they count.
- DNA Calc does not copy this: its answers never depend on formulas calculated earlier.

## Files

- [excel-lambda-damage-2026-12-19/](excel-lambda-damage-2026-12-19/): the six runs' probe sets,
  triggers and answers, each answered file with the capture's provenance.
- Kept on the Windows test PC and not copied here: the guards and logs of these runs
  (`codex-runs/excel-hangs/pin`), the clean single-runaway run (`codex-runs/excel-hangs/clean`), the
  12-16 re-ask (`codex-runs/excel-hangs/w1216`), the service windows
  (`codex-runs/excel-service-v2/scratch/runaway-windows.json`) and the broker logs.
