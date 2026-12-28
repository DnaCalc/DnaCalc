# The Mac batch

DNA Calc on a Mac gives the answers of Excel for Windows, on Intel unless AMD is chosen (Govert, 27 December 2026). Excel for
Mac answers otherwise in some last digits. Here are its answers, with their values, so that a setting for it can be made later.

## `excel-for-mac.tsv`: what is known

782 answers of Excel for Mac 16.118.1 on an M3 Ultra (macOS 27.3), as a native program and under Rosetta, 26 December 2026:
the 224 questions of `../arm-batch` and the 558 of `../intel-batch`. From [issue 6](https://github.com/DnaCalc/DnaCalc/issues/6);
the counts there were made again from these files. Every number is its 64 bits.

| | |
|---|---|
| + - * / SQRT SUM SUMPRODUCT | rounded once, as plain 64-bit arithmetic: 224 of 224, the same under Rosetta |
| SIN COS TAN LN EXP ATAN | those of Apple's mathematics library: 281 of 281, compared by the tester. Native and Rosetta differ, because Apple's library has a half for each processor |
| ASIN ACOS ACOTH | Excel for Windows' own formulas, each step rounded once, with Apple's `atan` and `log`: 66 of 66 ([APPLE-LIBRARY.md](../mac-numerics/APPLE-LIBRARY.md)) |
| BESSELJ, BESSELY, BETA.DIST, BETADIST, BINOM.DIST, FV, GAMMA, GAMMA.DIST, GAMMA.INV, LOGEST, RATE, WEIBULL.DIST | of the 192 ordinary questions, 191 as we answer as Intel. Too few to say how they are calculated |
| COS and TAN of large arguments | here Excel for Windows is further from the true value (up to 3e-11 of it), because it reduces with a pi of 64 bits |

The columns: `mac_arm`, `mac_rosetta`; `excel_for_windows_on_amd` (empty where it was not asked); `dna_calc_on_intel`, our Intel
model; `double_only`, for the rounding questions. These answers are never to stand among the recorded answers of Excel for Windows.

## `questions.tsv`: what to ask next

Questions the fuzzer chose, up to twelve for a function, with ordinary numbers and an answer whose last bits tell something.
`dna_calc_on_amd` and `dna_calc_on_intel` are our answers of 26 December 2026, the same on the M3 and on a real Intel processor.
Functions that are known to make Excel hang are left out.

```
cargo xtask cells book write tools/mac-batch/questions.tsv mac.xlsx
osascript -e 'quit app "Microsoft Excel"'
open -a "Microsoft Excel" mac.xlsx      # wait until it has calculated, then File, Save As: mac-saved.xlsx
cargo xtask cells book read mac-saved.xlsx tools/mac-batch/questions.tsv answers-mac.tsv
```
