# model-drive

Drives one workbook as a program drives one: inputs in, calculate, answers out, many times over. The same case runs in DNA Calc and in Excel, and every answer is compared to its last bit. Two runs are compared for their values first and for their times second.

## Cases

`cargo xtask bench --models --save <folder>` writes the workbooks and their cases (`tools/xtask-harness/src/bench_models.rs` lists the kinds). A case is a workbook and a `<case>.drive.json` beside it:

```json
{
  "format": "dnacalc-drive/1",
  "case": "loan-s",
  "workbook": "loan-s.xlsx",
  "repeat": 2000,
  "each": [["ramp", "Loan!B2", 0.05, 0.000125, 400], ["read", "Loan!B8:B33"]],
  "whole": ["Loan!A1:F33"]
}
```

`case` is the name under which the results are written; the name of the file does not take its place. `setup` holds steps done once before the first repetition. `each` is one repetition. `whole` is read in full before the first repetition and after the last. `whole`, like `setup`, `each` and `addins`, is a list in square brackets even with one entry. A case that reads no value fails. `macros` allows the workbook's macros. `addins` names XLL files that are loaded before the workbook.

| step | what it does |
|---|---|
| `["ramp", cell, start, step, period]` | writes a number that goes up and starts again |
| `["label", cell, text, period]` | writes a text that ends in a number |
| `["block", range, seed]` | writes numbers in one call, the same ones in every run |
| `["cells", range, seed]` | the same, cell by cell |
| `["enter", cell, formula, period]` | enters a formula, `{i}` being the repetition |
| `["calculate"]`, `["calculate-full"]` | asks for a calculation |
| `["read", range]`, `["read-cells", range]` | reads values in one call or cell by cell |
| `["run", macro]` | runs a macro of the workbook |
| `["events", bool]`, `["manual", bool]` | events on or off, calculation manual or automatic |

A write under automatic calculation calculates before it returns, so its time holds the calculation.

## Routes

`cargo build -p model-drive` puts the program at `target/debug/model-drive`, and `cargo build -p calc-hosting-ffi` the library beside it. The routes `lib` and `model` need `--library` with the path of that library.

`model-drive run <case or folder> --route <route> --out <folder>`

| route | how the workbook is reached |
|---|---|
| `lib` | the C library's own calls for cells |
| `model` | Excel's object model by name, through the C library: what a COM client asks for, without COM |
| `com:<ProgID>` | COM on Windows, `Excel.Application` or DNA Calc's own server |
| `excel:<window handle>` | the Excel that a session host started (`tools/excel-session`), and no other |

`--library` names the DNA Calc library, `--processor` the processor its functions follow, `--threads` the calculation threads, `--repeat` replaces the case's own count.

With several rounds, each must give the first round's answers. Only where add-ins run on several threads is a difference noted instead (`differs_from_first`): Excel then calls a function registered with `#` sometimes before the cell it reads is calculated.

`--addins` is the folder with the XLLs that cases name; without it these cases are left out. Only the COM routes load an XLL. The `xll` models use our own fixture, which runs unchanged in Excel: `cargo build --release -p calc-xll-fixture --target x86_64-pc-windows-msvc`, copied to that folder as `fixture.xll`.

Use the PC's own processor model (3 for an AMD) when the values are compared with that PC's Excel, and the default when only time matters.

Each case leaves `<case>.times.json` and `<case>.answers.tsv`. `model-drive compare <folder> <folder> [--markdown <file>]` compares them, names the first values whose bits differ, and fails when there is one, when an answer is missing or when a round of either run failed. A run first removes what an earlier one left for its cases.

The answers hold every value of `whole`, and for `setup` and each repetition one digest of all that was read, which differs when any bit does. The values themselves stand beside the digest for a read of at most 32 cells. For a larger one, `whole` shows the values after a run with a smaller `--repeat`.

Excel's reference values come from one thread. A run with several is compared with them.
