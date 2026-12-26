# Database Lookups

An Excel add-in for fast lookups in Access databases. How to use it: [GUIDE.md](GUIDE.md).

## Build

`dotnet build DatabaseLookups.csproj -c Release` with the .NET SDK 11, on Windows or Linux, gives `bin/Release/net48/publish/DatabaseLookups.xll`:
one file, on .NET Framework 4.8, which is part of Windows. It is made with [Excel-DNA](https://excel-dna.net).

## Source

- `Functions.cs`: the worksheet functions.
- `SeekCursor.cs`: lookups and blocks over an index, for any engine.
- `DaoCursor.cs`: the Access database engine, called through its DAO interfaces.
- `OneThread.cs`: one lookup at a time, because the Access engine gets slower on several threads; closes the databases when unused.
- `Framework.cs`: what .NET Framework 4.8 lacks.
- `Tests`: `dotnet run -c Release -f net11.0` compares lookups and blocks with a plain search. It needs neither Excel nor Access.
- `Sample`: a database of made-up prices and a workbook. `make_workbook.py` (openpyxl) and `MakeSample.java` (Jackcess 5.0.4) write them.

MIT License, as DNA Calc. The licences of what the .xll file contains are in [LICENCES.txt](LICENCES.txt).
