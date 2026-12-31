# Writing B1 after adding Notes overwrites the loan amount on Sheet1

**High — a script can save a change to the wrong sheet.** Python, JavaScript and C# on Linux x86-64, libraries-v0.3.1 (`acc14436`), guides at `588c3093`.

1. Install the release wheel or Node package in a fresh folder following `docs/guide/libraries/python.md` or `javascript.md`. Run [wrong-tab.py](cases/wrong-tab.py) with Python 3 or [wrong-tab.mjs](cases/wrong-tab.mjs) with Node.
2. The script creates a workbook with 250000 in Sheet1!B1, then follows “Excel's object model” to add a worksheet and name it Notes.
3. Check the first and active sheet names. Compare the workbook's plain B1 read with the application's Range("B1").Value2.
4. Set B1 to 10 through the workbook, read it back, save and reopen in a fresh engine. Check both fully qualified addresses throughout.

| Stage | First and active sheet | Workbook B1 | Range B1 | Sheet1!B1 | Notes!B1 |
|---|---|---:|---:|---:|---:|
| After Add | Notes | 250000 | empty | 250000 | empty |
| After writing 10 | Notes | 10 | empty | 10 | empty |
| After reopening | Notes | empty | empty | 10 | empty |

**Observed** — Reading back B1 appears to confirm the write. The saved file has lost the original loan amount. Merely reopening switches which cell the same address reads.

**Expected** — With the same sheets in the same order and the same one active, a bare address should have a stable meaning across save and reopen. Neither library guide warns that it can keep pointing to the original sheet after another becomes first and active. Readers mixing the two APIs need to qualify every address after adding a sheet, even when they intend to reach the first sheet. Both qualified reads were stable.

**Reproduction** — 2/2 independent runs each in Python and JavaScript with new workbooks and fresh folders. The Python script writes two.xlsx. JavaScript reopens the returned bytes directly.

**C# cross-check** — In a new .NET 10 console project with the release DnaCalc.Excel 0.3.1 package, use [Import.cs](cases/Import.cs) as Program.cs and run `dotnet run`. After the sales test, the script writes 10 to B1 after adding Notes. Sheet1!B1 changes to 10, Notes!B1 stays empty and B1 reads empty after reopening. Reproduced in 2/2 independent projects.
