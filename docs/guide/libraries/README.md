# DNA Calc libraries

Excel's worksheet functions, formulas and workbooks as a library, for C, Python, C#, PowerShell, JavaScript and VBA.
It needs no Excel and no Office. The same workbook gives the same answers in all of them, because they are one engine.

This is a trial: names and layouts can still change. The packages are files on GitHub's
[Releases page](https://github.com/DnaCalc/DnaCalc/releases), under "DNA Calc libraries". They are not on PyPI, NuGet, npm or the
PowerShell Gallery yet, so a package there with such a name is not ours. To make them yourself, see
[Build and check](#build-and-check).

| You write | Package | Page |
|---|---|---|
| C or C++, or a binding for another language | `dnacalc-libraries-<version>-linux-x64.tar.gz`, `…-win-x64.zip`, `…-win-x86.zip` | [c.md](c.md) |
| Python 3.10 or later | `dnacalc-<version>-py3-none-….whl` | [python.md](python.md) |
| C# or another .NET language, .NET 10 | `DnaCalc.<version>.nupkg`, and `DnaCalc.Excel.<version>.nupkg` for Excel's object model | [csharp.md](csharp.md) |
| PowerShell 7.6 or later | `DnaCalc-PowerShell-<version>.zip` | [powershell.md](powershell.md) |
| JavaScript or TypeScript, in a browser or in Node 20 or later | `dnacalc-<version>.tgz` | [javascript.md](javascript.md) |
| VBA | `vba/DnaCalc.bas` in the C package | [vba.md](vba.md) |

Linux needs an x86-64 processor and glibc 2.28 or later (Debian 10, Ubuntu 20.04, RHEL 8). Windows has 64-bit and
32-bit builds. JavaScript runs anywhere. There are no builds for the Mac or for ARM processors yet.

## Three libraries, each inside the next

| Library | What it does | Size on Linux |
|---|---|---|
| `dnacalc_functions` | Calls one of Excel's functions with values: `PMT(0.01, 12, -1000)` | 6 MB |
| `dnacalc_formulas` | Also calculates a formula, shows its steps, says what is wrong with it, and helps an editor | 11 MB |
| `dnacalc` | Also opens, calculates, changes and saves workbooks, with macros and Excel's object model | 91 MB |

The C package has all three. The packages for Python, .NET and PowerShell carry only `dnacalc`, which contains the other two.
JavaScript has all three, and a program loads the one it imports.

## What to know in every language

- **An engine is one application.** It holds the settings, your own functions and the open workbooks. Make one, use it,
  close it. Two engines do not see each other.
- **An engine stays on the thread that made it.** From another thread each call is refused. For work side by side, make
  an engine on each thread. Closing counts too: only the engine's own thread can close it or one of its workbooks.
- **An Excel error is a value.** `=1/0` gives an error value that you can compare and write to a cell. An exception, or
  in C a status, means that DNA Calc refused the call itself: a name that does not exist, an address that cannot be read.
- **An array has rows and columns.** A flat list is one column, as cells below each other are. In C# and VBA, where Excel's
  own programs have it so, a flat array is one row. Rows that you write to cells must have the shape of the address: three
  rows of two for `A1:B3`, or the call is refused. A flat list also fills a row of cells.
- **One cell gives one value, and several cells give rows.** So does a function: `FILTER` answers a list when two rows match, and
  the value itself when one does. A program that passes an answer on must be ready for both. In a formula made with
  `engine.formula` each name stands for one cell: for several values, fill a range and give it a name. A text on its own is
  read as a number by `SUM` and as a formula when you set a cell, and in a list it is neither.
- **`D1#` is all that the formula in D1 fills,** as in a formula of Excel. Read it when you do not know how many rows there will be.
- **Nothing calculates before you read.** Write as many cells as you like; reading one calculates what it needs. A workbook
  whose file says that calculation is manual keeps to that, as in Excel: a read gives the last values until you call
  `calculate`. A change of format alone, or of the date system, calculates nothing either: use `calculate` with *everything*.
- **Setting and entering differ.** Setting a cell stores the value as it is, and a text that begins with `=` becomes a
  formula; inside a list of values it stays text. (In C, `dna_set` stores a text always, and `dna_enter` reads it.) Entering reads the text as Excel does
  when a person types: `24 Dec` becomes a date. In a cell with the number format Text, a formula stays a text, as in Excel.
  One formula for several cells goes in each of them, and its relative references go along.
- **A number has 15 digits.** Give longer numbers, such as identifiers of 16 digits or more, as texts. The wrappers refuse a whole
  number that a cell would have to round.
- **Formulas are written in English,** with commas between the arguments, whatever the locale. The locale decides how
  `TEXT`, `VALUE` and entered text read and write numbers and dates. It is `en-US` unless you choose another.
  The format that `shown` takes is written as `TEXT` has it in that locale, `0,00%` in German; a cell's `NumberFormat` is
  written as in English, and its `NumberFormatLocal` is the same format in the locale's own way.
- **Settings belong to an engine.** The functions that Python and JavaScript import by name (`from dnacalc.functions import PMT`)
  use an engine of their own with the default settings. To read regional text, or to follow a version of Excel, call the
  functions of the engine that has those settings.
- **Eight functions exist only inside a formula:** `LET`, `LAMBDA`, `MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL` and `MAKEARRAY`.
  Write them in a cell or in `engine.formula`; they cannot be called with values.
- **A date is a number of days,** as in Excel; its number format makes it look like a date. A native date that you give arrives as
  the same day in every workbook. A *number* that you read from a workbook that counts from 1904 is 1,462 less than elsewhere,
  so give it back to that workbook and not to a function of the engine.
- **A function of your own lives in your program,** not in the file. Whoever opens the workbook without it gets `#NAME?`. It cannot
  have the name of one of Excel's functions. A parameter with a type gets what Excel would give it: the text `"1,200.50"`
  as a number, by the engine's locale. Without a type, as always in JavaScript, it gets the cell's value as it is, and that can
  be an error: test for a number before you compare.
- **An empty cell becomes 0 on its way.** `=B2` and `XLOOKUP` give 0 for an empty cell, as in Excel, and so does a function of
  your own that answers nothing. To tell "no price yet" from "free", test the cell itself.
- **A formula that reads another workbook needs that workbook open.** The library opens no file that your program did not name.
  So `='/data/[prices.xlsx]Sheet1'!A1` gives `#REF!` while `prices.xlsx` is not open, except for cells whose values the workbook
  already keeps from before. Open the other workbook in the same engine, from the path in the formula, with the call that opens
  any workbook (`open_workbook` in Python, `openWorkbook` in JavaScript, `dna_workbook_open` in C). The formula then shows its
  value, and follows each change there. It keeps the last value when you close the other one.
- **Links that came with a file keep their saved values.** In a workbook that you opened, they take new values from another open
  workbook only in an engine that allows *unguarded* macros, because such a link reaches outside the file. A link that the file
  saved as `#REF!` stays so until then.
- **The object model has one active workbook.** Asking a workbook for its `application` makes it active, and `Activate` changes
  that. Keep the `application` in a variable while you switch.
- **Saving under a name is Save As.** The workbook is that file from then on.
- **Macros do not run** unless you allow them when you make the engine. *Guarded* macros work on the workbook but reach
  no files, network or programs. *Unguarded* ones can do what your program can do, so use that only for files you trust.
- **What DNA Calc cannot calculate, it says.** Such a cell gives a value of its own kind, `Unsupported`, and
  `why` has the reason; it never holds a guess. Rows that you read can contain it too, and it cannot be written to a cell, so
  test for it before you copy them. In C the cell's `state` is `DNA_UNSUPPORTED`.
  How far each function has been compared with Excel is on [dnacalc.com/status](https://dnacalc.com/status/).

## The same answers every time

Five settings of an engine decide what could otherwise change between two runs:

| Setting | Without it |
|---|---|
| a fixed date and time | `NOW`, `TODAY` and VBA's `Now` follow the clock |
| a seed | `RAND` and its relatives give new numbers |
| the locale | `en-US` |
| the processor: this machine's, Intel's or AMD's | this machine's, as in Excel |
| the version of Excel, such as 2611 | the newest that DNA Calc knows |

The fixed date and time counts from 1900, also for a workbook that counts from 1904. To repeat a run, keep the time you gave and
not what `NOW` answered.

The processor is about the last bit. Intel's and AMD's processors round some logarithms, powers and trigonometry
differently, and so does Excel on them. Choose `amd` or `intel` to have the same bits on every machine. The AMD
model is exact as far as we know; the Intel model is very close. A result that lies on the edge between two roundings can
even print differently on the two, so choose the same processor when you compare printed figures. Where there is no such processor, as in WebAssembly, the
AMD model is the default.

The version matters for the few functions that Excel itself changed. `DATE(10000,0,31)` is 31 December 9999 up to version
2609 of Excel and `#NUM!` from 2610 on. The versions 2606 to 2612 can be chosen, and another is refused. Microsoft calls
a version by its year and month: Excel shows it under *File*, *Account*.

## For an agent or a script

- Every example on these pages except those for VBA is run by `cargo xtask libraries`, and the `text` block after it is what it printed. So the
  code can be copied as it stands. The examples of one page build on each other, from the top down. On the page for C
  each one is a whole program.
- Ask the library what it can do instead of remembering it: every language lists the functions with their arguments and
  a description, and gives a formula's problems with their place in the text.
- To check a formula before it goes in a workbook, make a formula of it and read `problems`. An empty list means that it
  can be calculated.
- To explain a number, read the steps of its cell. A part that the formula did not need, such as the side that an `IF` did not take,
  is listed without a value: `dnacalc.Missing` in Python, `undefined` in JavaScript. Test for that before you format it, and read the
  result from the cell.
- The C headers are the contract. All wrappers use only them: `dnacalc_functions.h`, `dnacalc_formulas.h`, `dnacalc.h`.
- Larger samples stand in
  [`crates/calc-hosting-ffi/examples`](https://github.com/DnaCalc/DnaCalc/tree/master/crates/calc-hosting-ffi/examples),
  the same three in C, Python and JavaScript: `mortgage` (functions), `explain` (a formula) and `loan` (a workbook). Those for C# are in
  [`dotnet/examples`](https://github.com/DnaCalc/DnaCalc/tree/master/crates/calc-hosting-ffi/dotnet/examples), and PowerShell has `loan.ps1`.

## Build and check

In a clone of the repository, on Linux with an x86-64 processor:

```sh
cargo xtask libraries
```

It builds the libraries for Linux, Windows and WebAssembly, makes the packages in `target/libraries/packages`, installs
them in an empty folder and runs every sample and every example from there. It publishes nothing. What it needs for a
language and does not find, it names as `not run`: `cargo-zigbuild` for older Linux systems, `gcc-mingw-w64` and the Rust
targets for Windows, .NET 10, PowerShell 7.6 and Node. `cargo xtask libraries --quick` takes a minute or two and leaves
Windows and JavaScript out. The nightly build runs the whole.

The licence is MIT. Each package has the notices of the code it contains.
