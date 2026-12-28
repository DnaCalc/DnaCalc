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
because x87 has 53 bits there and DNA Calc must not use it.

When `own-same.tsv` differs in a line, `machine-probe block NAME` writes that block's questions and answers on both machines.

Everything here can be read by anyone. So only our own code and data that is public already: no workbooks of other people, no
formulas that make Excel hang, no secrets.
