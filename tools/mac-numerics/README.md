# The same bits on every machine

DNA Calc promises the answers of Excel for Windows on every system. An M processor has no x87, macOS has a mathematics
library of its own, and each compiler target does some things its own way. This folder compares machines, without Excel. The
workflow `mac-numerics` runs it on GitHub's machines: macOS on M and on Intel processors, Linux and Windows on Intel or AMD and on
ARM, the Intel build under Rosetta, and the Intel build on a Windows ARM machine. It starts by hand only (Actions, mac-numerics, Run workflow), one part at a time.

| Part | What it does | What must hold |
|---|---|---|
| `probe` | `calc-func`'s example `machine-probe`: the operations with one right answer, number text, dates in 23 calendars, 62 functions as Intel and as AMD. Also the system's own mathematics library, and on Intel and AMD processors the x87 atlas | `own-same.tsv` is the same file everywhere, and no line starts with `WRONG` |
| `tests` | the tests of `calc-value` and `calc-func`, with Excel's recorded answers | all pass |
| `vba` | CalcVBA's tests of arithmetic, its library, VM and JIT | all pass |
| `answers` | the questions the smart fuzzer chooses for every function, as Default, Intel and AMD | Intel and AMD the same everywhere. Default is the processor's own on x86 |
| `bank` | every recorded answer of Excel in CalcFunc-Evidence | the same differences as `crates/calc-func/differences.tsv` |
| `hunt` | on a Mac, the fuzzer searches for a question to which the ARM build and the Intel build under Rosetta answer otherwise | it finds none |

What the libraries of macOS, Windows and Linux answer, and what Excel for Mac does with Apple's, is in
[APPLE-LIBRARY.md](APPLE-LIBRARY.md); `library.py` makes its table from the `*-system.tsv.gz` of a probe.

The engine is not built for Windows on ARM (CalcVBA's JIT needs corosensei, which does not know it), so there only `probe` and
`tests` run. People with such a machine use the Intel build. The job "emulated on ARM" tests that one (`probe`, `tests`, `vba`),
because x87 has 53 bits there and DNA Calc must not use it. The argument `emulated` runs that job alone.

Windows' own C runtime (`ucrtbase`) also answers otherwise there. Of the questions with which our tests hold our copies of its
functions against it, it gives other bits to 349,767 of 12 million for ATAN2 and HYPOT, 107,948 of 14 million for SIN and COS,
77,599 of 10 million for SINH and COSH, 4,355 of 16 million for LOG, LOG10 and EXP and 226 of 800,000 for POW. DNA Calc carries the functions of the runtime on Intel and AMD, so its answers do
not change. An Excel that uses the runtime of such a machine may well give other last bits; nobody has measured that yet.

When `own-same.tsv` differs in a line, `machine-probe block NAME` writes that block's questions and answers on both machines.

Everything here can be read by anyone. So only our own code and data that is public already: no workbooks of other people, no
formulas that make Excel hang, no secrets.
