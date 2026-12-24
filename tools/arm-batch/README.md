# The ARM batch

Excel on an Intel or AMD processor calculates with 80-bit numbers and rounds to 64 bits when it stores one. ARM processors,
Apple's M processors among them, have no 80-bit numbers. This batch tells what Excel does there.

`questions.tsv` holds 224 calculations whose last bit differs between the two ways, and never changes:

- 210 of kind `rounding`: 30 each for + - * / SQRT SUM and SUMPRODUCT, with prices and rates people have.
- 14 `from workbooks`: formulas of workbooks from the web. In 34 files such cells hold the twice-rounded value, in 6 the other one.

`extended_then_double` is the answer of 80-bit arithmetic, which DNA Calc gives on every machine. Excel on an AMD PC
gave it for all 224 (16.0.20625.20232, 24 December 2026, `answers-amd.tsv`). `double_only` is that of plain 64-bit arithmetic, in the order of the arguments.

## Running it

On a machine with this repository:

```
cargo xtask cells book write tools/arm-batch/questions.tsv arm.xlsx
```

Quit the Excel you want to ask, on any machine, and open `arm.xlsx` with it as its first workbook. It then calculates while it opens.
Excel takes the calculation mode from the workbook opened first: if that one was set to manual, the file gets no values, and Excel does not say so.
Save it under another name and bring that file back:

```
cargo xtask cells book read arm-saved.xlsx tools/arm-batch/questions.tsv answers.tsv
```

It refuses a file without values. It prints which Excel answered and how many answers are as each column says, and writes all answers to `answers.tsv`. What the
result means, and what to ask next: [MAC_PLAN.md](../../docs/plan/MAC_PLAN.md), section 4.
`tools/intel-batch/questions.tsv` can be asked in the same way.
