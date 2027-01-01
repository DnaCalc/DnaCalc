# DNA Calc for VBA

VBA reaches DNA Calc in two ways, without Excel's help: from Excel's own VBA, and from CalcVBA, on Linux too.
[What holds in every language](README.md) is on its own page.

## Through `Declare`

Import `vba/DnaCalc.bas` of the C package in the project, and put the library where VBA finds it. The bitness of the library is
that of the program.

- On Windows: beside the program, or in a folder of `PATH`.
- In a workbook that DNA Calc runs on Linux: `libdnacalc.so` beside the workbook. `Declare` needs the macro level *unguarded*.

```vba
Dim book As LongPtr
Debug.Print DnaCall("PMT", 0.0925 / 12, 240, -250000)
book = DnaWorkbookNew()
DnaPut book, "A1", 5
DnaPut book, "B1", "=A1*2"
Debug.Print DnaGet(book, "B1")
DnaWorkbookSave book, "C:\Temp\made.xlsx"
DnaWorkbookClose book
```

On Linux give `DnaWorkbookSave` a Linux name, such as `/home/you/made.xlsx`. A name without a folder is a file in the folder where the
program was started.

A value is a `Double`, `String`, `Boolean`, `Empty` or an error such as `CVErr(2007)`. More than one is an array from `(1, 1)`. A flat array is one row, as
in Excel. Leave
an argument out as in `DnaCall("PMT", r, n, pv, , 1)`. `DnaUseProcessor 3`, before anything else, gives the last bits of AMD's
processors on every machine, and `DnaUseExcelVersion 2611` the answers of that version of Excel.

A cell that DNA Calc cannot calculate yet stops `DnaGet` with error 5, and a whole range with it. Where that can happen, read the cells one by
one with `On Error`. An error of Excel in a cell, such as `#DIV/0!`, is a value and stops nothing.

## Through COM, on Windows

`regsvr32 dnacalc.dll` registers the library for the current user, and `regsvr32 /u dnacalc.dll` takes that back. Any language with
COM can then use it, with Excel's object model:

```vba
Dim app As Object
Set app = CreateObject("DnaCalc.Application")
app.Workbooks.Add
app.Range("A1").Value = 5
app.Range("B1").Formula = "=A1*2"
Debug.Print app.Range("B1").Value
app.ActiveWorkbook.SaveAs "C:\Temp\made.xlsx"
```

It never answers to `Excel.Application`, so nothing meant for Excel comes here by accident.

These examples are not run by `cargo xtask libraries`, which runs on Linux. The same calls were tried in CalcVBA on Linux, and the
COM server from VBScript and PowerShell on Windows. The reference through Tools > References has not been tried yet.
