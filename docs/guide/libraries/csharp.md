# DNA Calc for .NET

Excel's functions, formulas and workbooks in C# and other .NET languages, without Excel. It needs .NET 10.
[What holds in every language](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/libraries/README.md) is on its own page.

Two packages: `DnaCalc`, and `DnaCalc.Excel`, which adds Excel's object model with the names of
`Microsoft.Office.Interop.Excel` and brings the first with it. They are not on nuget.org yet. Download both from
the [Releases page](https://github.com/DnaCalc/DnaCalc/releases), name the folder they stand in, and add them to a project, here a new one:

```sh
dotnet nuget add source /path/to/packages --name dnacalc
dotnet new console --output loans
cd loans
dotnet add package DnaCalc.Excel
```

The examples below are one program from top to bottom: put them in `Program.cs` and start it with `dotnet run`.

## Functions

```csharp
using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

DnaCalcFunctions excel = new();
Console.WriteLine($"{excel.PMT(0.0925 / 12, 240, -250_000):F2}");
Console.WriteLine(excel.XLOOKUP("milk", new[] { "bread", "milk" }, new[] { 18.5, 21.99 }));
Console.WriteLine(excel.Call("STDEV.S", new[] { 2.0, 4, 4, 5 }));
excel.Dispose();
```

```text
2289.67
21.99
1.2583057392117916
```

A one-dimensional array is one row, as in Excel-DNA; `object[,]` and `double[,]` are rows and columns, and answers count from 0.
`Call` takes the arguments of the function, so C# spreads an `object[]` that stands alone over them. Write `(object)values` to give it as
one argument.

## Settings

`DnaCalcFunctions` has functions only, `DnaCalcFormulas` adds formulas, and `DnaCalcEngine` adds workbooks. All take the
same settings.

```csharp
DnaCalcEngine german = new(locale: "de-DE", now: new DateTime(2026, 12, 24, 9, 30, 0), seed: 7, processor: DnaCalcProcessor.Amd);
Console.WriteLine($"{german.TEXT(1234.5, "#.##0,00")} {german.TEXT(german.TODAY(), "TTTT")} {german.Processor}");
german.Dispose();
```

```text
1.234,50 Donnerstag Amd
```

## A formula

```csharp
DnaCalcEngine engine = new();
DnaCalcFormula total = engine.Formula("=SUM(A1:A3)*B1");
total["A1:A3"] = new[] { 1.0, 2, 3 };
total["B1"] = 10;
Console.WriteLine($"{total.Value}, shown as {total.Shown("0.00")}, from {string.Join(" and ", total.Reads)}");

foreach (DnaCalcFormulaProblem problem in engine.Formula("=SUM(A1, (2)").Problems)
    Console.WriteLine($"{problem.Start} {problem.Message}");
```

```text
60, shown as 60.00, from Sheet1!A1:A3 and Sheet1!B1
12 expected ')'
```

## A workbook

```csharp
DnaCalcWorkbook book = engine.NewWorkbook();
book["A1:B3"] = new object[,] { { "Amount", 250_000 }, { "Months", 240 }, { "Rate", 0.0925 } };
book["A4"] = "Payment";
book["B4"] = "=PMT(B3/12, B2, -B1)";
Console.WriteLine($"{book["B4"]:F2} {book.Formula("B4")}");

book["B3"] = 0.115;
Console.WriteLine($"{book["B4"]:F2}");
foreach (DnaCalcFormulaStep step in book.Steps("B4"))
    Console.WriteLine($"{new string(' ', 2 * step.Depth)}{step.Text} = {step.Value:0.####}");
book.Save("loan.xlsx");

DnaCalcWorkbook again = engine.OpenWorkbook("loan.xlsx");
Console.WriteLine($"{again["A4"]} {again["Sheet1!B4"]:F2}");
```

```text
2289.67 =PMT(B3/12, B2, -B1)
2666.07
    B3 = 0.115
  B3/12 = 0.0096
  B2 = 240
    B1 = 250000
  -B1 = -250000
PMT(B3/12, B2, -B1) = 2666.0741
Payment 2666.07
```

A cell gives a `double`, `string`, `bool`, `DnaCalcEmpty` or `DnaCalcError`, as an Excel-DNA function gets them. More
than one cell is an `object[,]`. An Excel error is a value; a call that DNA Calc refuses throws `DnaCalcException`.

```csharp
book["E1"] = "=1/0";
Console.WriteLine($"{book["E1"]} {book["E1"] is DnaCalcError.ExcelErrorDiv0}");
try { _ = book["NoSuchSheet!A1"]; }
catch (DnaCalcException why) { Console.WriteLine($"refused: {why.Message}"); }
```

```text
ExcelErrorDiv0 True
refused: "NoSuchSheet!A1" names no cells of this workbook
```

A cell that DNA Calc cannot calculate yet gives `DnaCalcUnsupported.Value`, which is not an empty cell. `book.Why` has the reason.

```csharp
book["E2"] = "=STOCKHISTORY(\"MSFT\", 46000)";
Console.WriteLine($"{book["E2"]} {book["E2"] is DnaCalcUnsupported} {book.Why("E2") is string}");
```

```text
unsupported True True
```

## A function of your own

The types of the parameters convert what the cells hold, by Excel's rules: `double`, `int`, `long`, `decimal`, `bool`, `string` and
`DateTime`. A nullable type such as `double?` gets null for an empty cell or an argument left out. A whole number is rounded to
the nearest, and from halfway to the even one; one too large for the type gives `#VALUE!`. `double[]` and `object[]` get the only
column of an area, or its first row: take `double[,]` or `object[,]` for more. An exception gives `#VALUE!`.

```csharp
engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);
book["B3"] = "=RATE_FOR(712)";
Console.WriteLine($"{book["B3"]} {book["B4"]:F2}");
```

```text
0.0925 2289.67
```

## Excel's object model

`book.Application()` is Excel's `Application`, and calling it makes this workbook active. Its classes have the names and members of
`Microsoft.Office.Interop.Excel`, so code written for that mostly compiles here. There is no COM in it, but the values are COM's: `Value2` gives null for an empty cell and
an `int` such as -2146826246 for `#N/A`. Test for that before you write a value elsewhere, or use `book[...]`, whose errors stay errors.
What Excel refuses, such as the name of a sheet that does not exist, throws `COMException` here, on Linux too, and not `DnaCalcException`.

```csharp
Excel.Application application = book.Application();
application.Range["B4"].NumberFormat = "#,##0.00";
application.Range["A1:A4"].Font.Bold = true;
Excel.Worksheet sheet = (Excel.Worksheet)application.ActiveWorkbook.Worksheets.Add();
sheet.Name = "Notes";
Console.WriteLine($"{application.Range["Sheet1!B4"].Text} {application.ActiveWorkbook.Worksheets.Count}");
```

```text
2,289.67 2
```

## With Excel-DNA

The values follow `ExcelDna.Integration`. `<ExcelDnaNames>true</ExcelDnaNames>` in a project gives them its names too:
`ExcelError`, `ExcelEmpty` and `ExcelMissing`. The project must then refer to `DnaCalc` itself (`dotnet add package DnaCalc`), and not only
through `DnaCalc.Excel`. Leave it out in a project that also refers to `ExcelDna.Integration`, which has its own.

## Which functions there are

```csharp
foreach (DnaCalcFunctionInfo one in engine.List())
    if (one.Name == "XLOOKUP") Console.WriteLine($"{one.Signature}\n{one.Description}");
engine.Dispose();
```

```text
XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
The item matching a search in one array, taken from another, with a fallback and match options
```

## After closing

Closing the engine closes its workbooks and formulas. A call on one that is closed is refused.

```csharp
try { Console.WriteLine(book["B4"]); }
catch (DnaCalcException why) { Console.WriteLine($"refused: {why.Message}"); }
```

```text
refused: the engine is closed
```
