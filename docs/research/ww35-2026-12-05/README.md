# ww35 Excel readings (2026-12-05)

Excel 16.0 build 20625 (20625.20108), Windows 11 x64, AMD Ryzen 7 4800H, regional settings en-ZA (short date yyyy/mm/dd,
decimal point, thousands separator space, currency R). Every Excel ran on a private desktop
(`tools/excel-session/on-private-desktop.ps1`), saved only under the lane folder, and was stopped by PID. Own work, MIT.
The `*-job.ps1` files wrote the readings next to them (they ran as standalone COM jobs, not through the session host).

| Files | Question | Used by |
|---|---|---|
| `typed-entry*.tsv/json`, `typed-entry-job.ps1` | 97 typed texts through Range.Value, Formula, FormulaLocal, Value2 into General cells: NumberFormat, Value2, Text | dc-b1l, dc-ye8dd (the number format Excel applies has no carrier in `CellInput` yet) |
| `legacy-array.tsv` | OFFSET/INDIRECT arrays, 3-D references and SUM inside SUMPRODUCT in legacy (Formula) and dynamic (Formula2) cells | dc-xiigx, dc-wlv2t |
| `tev1-matrix-live.tsv`, `tev1-matrix-reopen.tsv`, `tev1b-matrix-live.tsv`, `tev1-job.ps1`, `tev1b-job.ps1`, `tev1b-forms.txt` | the Lotus evaluation (`Worksheet.TransitionExpEval`) flag-on/flag-off matrix, 559 + 66 formulas; the reopened file reads the same and keeps the flag on `On` only | dc-4oy5 |
| `sk31-readings.txt`, `sk31-job.ps1` | AutoFill xlLinearTrend (9) / xlGrowthTrend (10) of one, two and three seeds incl. zero and negative; Range.DataSeries with Trend; the Ctrl+6 key could not be driven on a private desktop (SendKeys changed nothing) | dc-s2xup |
| `cs1-imreal.tsv`, `imreal-job.ps1` | IMREAL/IMAGINARY/IMABS of extreme-exponent complex texts | dc-mci5i |

Lotus findings (flag on = `On` sheet, default = `Off`): a text operand (cell, literal, function result, name, array element; numeric
text and empty text included) reads as 0 in + - * / ^, unary -, `--`, %; a comparison of a number with text or a logical reads the text as 0
and the logical as 1/0 (two texts compare as texts); `&` gives #VALUE! for an operand that is not text (number, logical, blank);
IF/NOT/AND/OR read a text as 0 (IF("abc",..) takes the false branch); numeric text is NOT read as its number. Function arguments
differ by origin: SUM(A1,5) over a text cell ignores the text (as default), a text literal or function result counts as 0
(`SUM("abc",5)` 5, `COUNT("abc")` 1, `AVERAGE("abc",3)` 1.5, `MIN("abc")` 0), `PRODUCT(A5,A1)` over a text cell is 0, `SUM(A1:A5)` counts the TRUE in A4 as 1.
The engine reads text as 0 in the operators, comparisons and `&` (calc-func arithmetic.rs, comparison.rs, text.rs); the function-argument
and IF/NOT/AND/OR rows remain open under dc-4oy5 (they need the reference-versus-value origin at the call).
