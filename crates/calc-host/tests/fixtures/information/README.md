# Excel's answers to the GET functions

Excel for Windows 16.0.20625 (English, United States settings), 25 December 2026, asked through its C API by
`crates/calc-xll-host/tests/fixtures/information_addin.c`.

- `info.xlsm`: the workbook that was asked about. Its sheets `FCell` and `FOther` call the add-in's functions
  (InfoM is a macro-type function, InfoP a plain one, InfoS a thread-safe one) and `FName` uses the functions in
  defined names. The saved values are Excel's.
- `answers.tsv`: 5,976 questions of the add-in's command InfoList, each with its name, function number, five operands
  and Excel's answer. The part of the name before the colon is the sheet in front.
- `cells-that-differ.txt`: the formula cells of `info.xlsm` where DNA Calc gives another value or refuses.

Another 471 answers of the command are not here. DNA Calc refuses 283 and answers 167 otherwise. Eight name an object's
kind or a folder. The other 13 are the
place of the group Group: Excel saved `info.xlsm` after those answers, and wrote another place for it. Most of the 450 belong to the
computer that Excel ran on (folders, the user's name, the size of the window), to the toolbars of Excel 95 and to the
place of a chart's parts. Names and folders of that computer were taken out.
