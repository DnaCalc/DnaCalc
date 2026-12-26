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
| `dnacalc` | Also opens, calculates, changes and saves workbooks, with macros and Excel's object model | 66 MB |

The C package has all three. The packages for Python, .NET and PowerShell carry only `dnacalc`, which contains the other two.
JavaScript has all three, and a program loads the one it imports.

## What to know in every language

- **An engine is one application.** It holds the settings, your own functions and the open workbooks. Make one, use it,
  close it. Two engines do not see each other.
- **An engine stays on the thread that made it.** From another thread each call is refused. For work side by side, make
  an engine on each thread.
- **An Excel error is a value.** `=1/0` gives an error value that you can compare and write to a cell. An exception, or
  in C a status, means that DNA Calc refused the call itself: a name that does not exist, an address that cannot be read.
- **An array has rows and columns.** A flat list is one column, as cells below each other are.
- **Nothing calculates before you read.** Write as many cells as you like; reading one calculates what it needs.
- **Setting and entering differ.** Setting a cell stores the value as it is, and a text that begins with `=` becomes a
  formula; inside a list of values it stays text. (In C, `dna_set` stores a text always, and `dna_enter` reads it.) Entering reads the text as Excel does
  when a person types: `24 Dec` becomes a date.
- **Formulas are written in English,** with commas between the arguments, whatever the locale. The locale decides how
  `TEXT`, `VALUE` and entered text read and write numbers and dates. It is `en-US` unless you choose another.
- **A date is a number of days,** as in Excel; its number format makes it look like a date.
- **Macros do not run** unless you allow them when you make the engine. *Guarded* macros work on the workbook but reach
  no files, network or programs. *Unguarded* ones can do what your program can do, so use that only for files you trust.
- **What DNA Calc cannot calculate, it says.** Such a cell gives a value of its own kind, `Unsupported`, and
  `why` has the reason; it never holds a guess. In C the cell's `state` is `DNA_UNSUPPORTED`.
  How far each function has been compared with Excel is on [dnacalc.com/status](https://dnacalc.com/status/).

## The same answers every time

Five settings of an engine decide what could otherwise change between two runs:

| Setting | Without it |
|---|---|
| a fixed date and time | `NOW` and `TODAY` follow the clock |
| a seed | `RAND` and its relatives give new numbers |
| the locale | `en-US` |
| the processor: this machine's, Intel's or AMD's | this machine's, as in Excel |
| the version of Excel, such as 2611 | the newest that DNA Calc knows |

The processor is about the last bit. Intel's and AMD's processors round some logarithms, powers and trigonometry
differently, and so does Excel on them. Choose `amd` or `intel` to have the same bits on every machine. The AMD
model is exact as far as we know; the Intel model is very close. Where there is no such processor, as in WebAssembly, the
AMD model is the default.

The version matters for the few functions that Excel itself changed. `DATE(10000,0,31)` is 31 December 9999 up to version
2609 of Excel and `#NUM!` from 2610 on. The versions 2606 to 2612 can be chosen, and another is refused. Microsoft calls
a version by its year and month: Excel shows it under *File*, *Account*.

## For an agent or a script

- Every example on these pages is run by `cargo xtask libraries`, and the `text` block after it is what it printed. So the
  code can be copied as it stands. The examples of one page build on each other, from the top down. On the page for C
  each one is a whole program.
- Ask the library what it can do instead of remembering it: every language lists the functions with their arguments and
  a description, and gives a formula's problems with their place in the text.
- To check a formula before it goes in a workbook, make a formula of it and read `problems`. An empty list means that it
  can be calculated.
- To explain a number, read the steps of its cell.
- The C headers are the contract. All wrappers use only them: `dnacalc_functions.h`, `dnacalc_formulas.h`, `dnacalc.h`.
- Larger samples stand in
  [`crates/calc-hosting-ffi/examples`](https://github.com/DnaCalc/DnaCalc/tree/master/crates/calc-hosting-ffi/examples),
  the same three in each language: `mortgage` (functions), `explain` (a formula) and `loan` (a workbook).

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
