# Excel's answers to the GET functions

Excel for Windows 16.0.20625 (English, United States settings), 25 December 2026, asked through its C API by
`crates/calc-xll-host/tests/fixtures/information_addin.c`.

- `info.xlsm`: the workbook that was asked about. Its sheets `FCell` and `FOther` call the add-in's functions
  (InfoM is a macro-type function, InfoP a plain one, InfoS a thread-safe one) and `FName` uses the functions in
  defined names. The saved values are Excel's.
- `answers.tsv`: 5,976 questions of the add-in's command InfoList, each with its name, function number, five operands
  and Excel's answer. The part of the name before the colon is the sheet in front.
- `cells-that-differ.txt`: the formula cells of `info.xlsm` where DNA Calc gives another value or refuses.

Another 471 answers of the command are not here. DNA Calc refuses 283 of them and answers 167 otherwise. Most of these
belong to the computer that Excel ran on (folders, the user's name, the size of the window), to the toolbars of Excel 95
and to the place of a chart's parts. The place of the group is left out too: Excel saved `info.xlsm` after its answers,
and wrote another place for the group. Names and folders of that computer were taken out.

152 of the answers in `answers.tsv` are of GET.CHART.ITEM where Excel itself fails with status 32. DNA Calc refuses that function always,
with the same status, so they say nothing about it. The workbook has no links, so GET.LINK.INFO is tested only without one.
