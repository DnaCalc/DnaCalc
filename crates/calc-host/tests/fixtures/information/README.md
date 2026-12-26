# Excel's answers to the GET functions

Excel for Windows 16.0.20625 (English, United States settings), 25 December 2026, asked through its C API by
`crates/calc-xll-host/tests/fixtures/information_addin.c`.

- `info.xlsm`: the workbook that was asked about. Its sheets `FCell` and `FOther` call the add-in's functions
  (InfoM is a macro-type function, InfoP a plain one, InfoS a thread-safe one) and `FName` uses the functions in
  defined names. The saved values are Excel's.
- `answers.tsv`: 5,979 questions of the add-in's command InfoList, each with its name, function number, five operands
  and Excel's answer. The part of the name before the colon is the sheet in front.
- `cells-that-differ.txt`: the formula cells of `info.xlsm` where DNA Calc gives another value or refuses.

Another 472 answers of the command are not here. DNA Calc refuses 283 of them and answers 168 otherwise. Most of these
belong to the computer that Excel ran on (folders, the user's name, the size of the window), to the toolbars of Excel 95
and to the place of a chart's parts. The place of the group is left out too: Excel saved `info.xlsm` after its answers,
and wrote another place for the group. So is GET.DOCUMENT(53) of `Chart1`: it was 1 before Excel saved the file, which
gave the chart sheet its landscape page. Names and folders of that computer were taken out.

152 of the answers in `answers.tsv` are of GET.CHART.ITEM where Excel itself fails with status 32. DNA Calc refuses that function always,
with the same status, so they say nothing about it. The workbook has no links, so GET.LINK.INFO is tested only without one.

## Excel's own commands

Excel for Windows 16.0.20729 (English, United States settings), 25 December 2026, asked by the same add-in. Excel ran
without a screen, so what depends on a drawn window (the fitted width of a column) says little.

- `play.xlsx`: the workbook before the first command. Its calculation mode and selection were set in the file by hand, to
  what Excel had when it was asked.
- `commands.tsv`: 300 calls in the order they ran, those named `Play` and those named `Names` each in a new copy of the
  workbook: a command (`xlc...`), then questions that show what it did. Each line has a name, a function number, ten
  operands and Excel's answer. Commands that DNA Calc does not have, with their questions, were left out.
- `commands-that-differ.txt`: the lines where DNA Calc answers otherwise. FORMULA.GOTO without a reference is refused, the
  areas of a selection come in another order, the command line has no window to scroll, and the name of a new workbook has
  another number, as that Excel had made some before.
