# How much spreadsheet do you need?

The same calculation can live in a cell, a script or your application. Start with the smallest part that does the job.

DNA Calc's libraries calculate as Excel does, in your own program. You need no Excel and no Office on the
computer, and nothing is sent to a server. They come for [C](#c), [Python](#python), [C#](#csharp), [PowerShell](#powershell),
[JavaScript](#javascript) and [VBA](#vba). They are free and open source, under the MIT licence.

| You have | Use |
|---|---|
| The arguments, and you want the answer | [One function](#functions) calls an Excel function with your values |
| A formula that somebody wrote in Excel | [A formula](#formulas) calculates it with your inputs, and shows its steps |
| A calculation with many cells | [A workbook](#workbooks) opens, changes, calculates and saves an Excel file |

These are three libraries, and each contains the one before it, so you can start small and move up. The packages for Python, .NET and
PowerShell hold all three.

## One function {#functions}

“I know the arguments. I want the answer.” A loan of 250,000 is paid back over 240 months at 9.25% a year. Excel's `PMT` gives the
monthly payment:

```python
from dnacalc.functions import PMT

print(round(PMT(0.0925 / 12, 240, -250_000), 2))
```

```text
2289.67
```

The library is `dnacalc_functions` in C and `dnacalc/functions` in JavaScript.
[The Handbook](https://handbook.dnacalc.com/catalogue/index.html) describes each function and how closely it has been compared with Excel.

## A formula {#formulas}

“The person who wrote this knows Excel.” Let them give you the formula. Your program supplies the inputs, and can ask how the
answer came about:

```python
import dnacalc

engine = dnacalc.Engine()
payment = engine.formula("=PMT(rate/12, months, -amount)",
                         rate=0.0925, months=240, amount=250_000)
print(payment.shown("#,##0.00"))

bonus = engine.formula("=IF(A1>10,A1*2,0)")
bonus["A1"] = 12
for step in bonus.steps:
    print("  " * step.depth + step.text, "=", step.value)
```

```text
2,289.67
    A1 = 12.0
  A1>10 = True
    A1 = 12.0
  A1*2 = 24.0
IF(A1>10,A1*2,0) = 24.0
```

The library is `dnacalc_formulas` in C and `dnacalc/formulas` in JavaScript. You can try a formula in the browser first, in the [Formula Explorer](/onecalc/#f=%3DPMT%280.0925%2F12%2C240%2C-250000%29).

## A workbook {#workbooks}

“The calculation already has hundreds of cells.” Open a copy, change an assumption and read the results. This example makes its own
small workbook first:

```python
book = engine.new_workbook()
book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
book["A4"] = "Payment"
book["B4"] = "=PMT(B3/12, B2, -B1)"
book.save("loan.xlsx")

copy = engine.open_workbook("loan.xlsx")
copy["B3"] = 0.115
print(round(copy["B4"], 2))
copy.save("loan-at-11.5.xlsx")
```

```text
2666.07
```

The library is `dnacalc` in every language. Macros in a workbook do not run unless your program allows them; [macro security](/help/macros/) explains the levels. When DNA Calc
cannot calculate a cell yet, the cell says so and gives the reason. It never holds a guess.

## The same loan in your language {#languages}

All of them use one engine, so they give the same answers.

These are trial versions, and names can still change. You download them from GitHub. They are **not yet on PyPI, NuGet, npm or the
PowerShell Gallery**: a package there with such a name is not ours.
The program `dnacalc` on crates.io is not ours either.

| Language | You need | Download |
|---|---|---|
| C, C++ | Linux x86-64, or Windows | [Linux]({{download}}/dnacalc-libraries-{{version}}-linux-x64.tar.gz) · [Windows 64-bit]({{download}}/dnacalc-libraries-{{version}}-win-x64.zip) · [Windows 32-bit]({{download}}/dnacalc-libraries-{{version}}-win-x86.zip) |
| Python | Python 3.10 or later | [Linux]({{download}}/dnacalc-{{version}}-py3-none-manylinux_2_28_x86_64.whl) · [Windows 64-bit]({{download}}/dnacalc-{{version}}-py3-none-win_amd64.whl) · [Windows 32-bit]({{download}}/dnacalc-{{version}}-py3-none-win32.whl) |
| C#, .NET | .NET 10 | [DnaCalc]({{download}}/DnaCalc.{{version}}.nupkg) · [DnaCalc.Excel]({{download}}/DnaCalc.Excel.{{version}}.nupkg) |
| PowerShell | PowerShell 7.6 or later | [Module]({{download}}/DnaCalc-PowerShell-{{version}}.zip) |
| JavaScript, TypeScript | A browser, or Node 20 or later | [Package]({{download}}/dnacalc-{{version}}.tgz) |
| VBA | Excel on Windows, or DNA Calc | In the C package |

There are no builds for the Mac or for ARM processors yet, except JavaScript, which runs on any system.
[Checksums and release notes]({{release}}) are with version {{version}} on GitHub.

### Python {#python}

```sh
pip install ./dnacalc-{{version}}-py3-none-manylinux_2_28_x86_64.whl
```

The three examples above are Python. [Python guide]({{guide}}/python.md)

### C# {#csharp}

```sh
dotnet nuget add source /path/to/the/downloads --name dnacalc
dotnet add package DnaCalc
```

```csharp
using System;
using DnaCalc;

using DnaCalcFunctions excel = new();
Console.WriteLine($"{excel.PMT(0.0925 / 12, 240, -250_000):F2}");
```

```text
2289.67
```

The package `DnaCalc.Excel` adds Excel's object model with the names of `Microsoft.Office.Interop.Excel`, so code written for that
mostly compiles with it. [C# guide]({{guide}}/csharp.md)

### PowerShell {#powershell}

```pwsh
Expand-Archive DnaCalc-PowerShell-{{version}}.zip ($env:PSModulePath -split [IO.Path]::PathSeparator)[0]
```

This puts the module in your own folder for modules, on Windows and on Linux.

```powershell
Import-Module DnaCalc
$payment = Invoke-DnaFunction PMT -rate (0.0925 / 12) -nper 240 -pv_ -250000
'{0:f2}' -f $payment
```

```text
2289.67
```

[PowerShell guide]({{guide}}/powershell.md)

### JavaScript {#javascript}

```sh
npm install ./dnacalc-{{version}}.tgz
```

```js
import { PMT } from "dnacalc/functions";

console.log(PMT(0.0925 / 12, 240, -250_000).toFixed(2));
```

```text
2289.67
```

It calculates in the browser itself, with WebAssembly. The functions alone are a file of 4 MB, and workbooks one of 67 MB.
[JavaScript guide]({{guide}}/javascript.md)

### C {#c}

Save the program below as `loan.c` first.

```sh
tar xzf dnacalc-libraries-{{version}}-linux-x64.tar.gz
export PKG_CONFIG_PATH=$PWD/dnacalc-libraries-{{version}}-linux-x64/lib/pkgconfig
export LD_LIBRARY_PATH=$PWD/dnacalc-libraries-{{version}}-linux-x64/lib
cc loan.c $(pkg-config --cflags --libs dnacalc_functions) -o loan && ./loan
```

```c
#include <dnacalc_functions.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    const dna_table *answer;
    if (dna_engine_new(NULL, &engine) != DNA_OK) return 1;

    dna_value given[] = {
        dna_number(0.0925 / 12), dna_number(240), dna_number(-250000)
    };
    if (dna_call(engine, u"PMT", given, 3, &answer) == DNA_OK) {
        printf("%.2f\n", answer->cells[0].as.number);
        dna_free(answer);
    }
    dna_engine_free(engine);
    return 0;
}
```

```text
2289.67
```

Any language that can call C can use these libraries. [C guide]({{guide}}/c.md)

### VBA {#vba}

Import `vba/DnaCalc.bas` from the C package, and put `dnacalc.dll` in a folder of `PATH`. On Linux, for macros that DNA Calc runs, put
`libdnacalc.so` beside the workbook. The macro level must be [Unguarded](/help/macros/), because the macro calls a library outside
the workbook.

```vba
Debug.Print Format(DnaCall("PMT", 0.0925 / 12, 240, -250000), "0.00")
```

```text
2289.67
```

This example has been run in DNA Calc on Linux, not yet in Excel. On Windows the library can also be registered as `DnaCalc.Application`, which has Excel's object model for any language that can use
COM. [VBA guide]({{guide}}/vba.md)

## The same bits as Excel {#bits}

A computer stores a number in 64 bits, and there are gaps between the numbers it can store. One step to the next is a **unit in the last
place**, or ULP. Even one step can change the result of a comparison further on. DNA Calc aims for 0 ULP from Excel. Where a function is not
there yet, [the status page](/status/) says so.

Excel itself gives different last bits for some functions on Intel's and AMD's processors. By default the libraries follow the processor they
run on, as Excel does. Your program can choose `intel` or `amd` instead, and then every computer gives the same bits. It can
also fix the date and time, the random numbers, the regional settings and the version of Excel.
[Settings in the guide]({{guide}}/README.md)

## Underneath: soft_x87 {#x87}

The x87 is the part of a PC's processor that calculates with 80 bits. Older programs use it, and so does Excel for some functions. Intel's
and AMD's do not always give the same last bit. [soft_x87](https://github.com/DnaCalc/soft_x87) gives the logarithms, exponentials and
angles of either one in software, the same on every machine:

| In Python | Gives |
|---|---|
| `soft_x87.ln(121.78, "intel")` | 4.802216138180428 |
| `soft_x87.ln(121.78, "amd")` | 4.8022161381804285 |

It knows nothing of spreadsheets, and you can use it without DNA Calc, from Python, JavaScript, C#, C or Rust. The packages are with
[version 0.1.0](https://github.com/DnaCalc/soft_x87/releases/tag/v0.1.0) on GitHub, for Windows, Linux and macOS, and not yet on PyPI,
npm, NuGet or crates.io. A small example asks
[which maker's processor calculated these logarithms](https://gist.github.com/govert/abb3c87454fbc5c99e116ad2b2e8a908).

Neither model has a known difference from the processors. That is no proof, and
[its page on GitHub](https://github.com/DnaCalc/soft_x87#how-close-it-is) says what was compared. Sines and cosines are there for Intel only.

## Tell us

Something missing, or an answer that differs from Excel? [Open an issue](https://github.com/DnaCalc/DnaCalc/issues) on GitHub, where
[all the code](https://github.com/DnaCalc/DnaCalc) is too.
