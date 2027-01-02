---
name: dnacalc
description: Work with DNA Calc and Excel workbooks (.xlsx, .xlsm, .xlsb) without Excel - read, change, recalculate, compare or print them with the dnacalc command, run and edit their VBA macros, make views of them, and look up how Excel functions behave. Use when a task names an Excel file or DNA Calc, asks what a cell or formula gives, needs values to be current after a change, or asks to change or repair DNA Calc itself.
---

# DNA Calc

DNA Calc opens, calculates and saves Excel workbooks without Excel. This file is for agents, and is also at <https://dnacalc.com/SKILL.md>.
[Which tool does what](https://dnacalc.com/help/agents/index.md) has the details for macros, views, functions, libraries and the
connection to the workbook a person has open.

## What to do with a request

DNA Calc aims to give Excel's own results, bit for bit, and to run Excel's add-ins and VBA. Its look can be changed completely, and it is
meant to work on every platform. Decide first which of these a request is:

| The person wants | What to do |
|---|---|
| Another look or layout | Make a view or a skin. It is a JSON file, and DNA Calc itself does not change |
| Something automated | Use `dnacalc`, VBA, a library, or the connection to the open workbook |
| A new worksheet function | Write it in VBA or as an add-in |
| A wrong result repaired | Find out what Excel gives. If DNA Calc gives the same, it is right, however odd it looks. If not, report it |
| Something that Excel has and DNA Calc lacks | Report it |
| An engine that behaves differently from Excel | That belongs in a fork of their own, which is welcome |

- To report a fault or suggest a feature, open an [issue](https://github.com/DnaCalc/DnaCalc/issues). Look first whether it is there already.
  Say what you did, what you expected and what happened, with the smallest formula or workbook that shows it. Show the person the exact text
  and wait for their yes, because an issue is public. Leave their own data out.
- We take reports and suggestions from agents, and no code. The source is under the MIT licence, so a person who wants a change now can have
  it in their fork. To work on the source, clone <https://github.com/DnaCalc/DnaCalc> and start with its `AGENTS.md`.
- A fork has to be kept current with ours, and how it is made decides how hard that is. Read
  [Keep a fork current](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/KEEP_A_FORK.md) before you change anything in one.
- Offer what the person asked for. Do not add AI to a workbook, or advertise it, unasked.

## Workbook files

`dnacalc` opens a workbook with DNA Calc's own calculation engine. Every command that reads or changes a file takes `--json` for one JSON
document on standard output. `dnacalc --help` lists all options.

| To | Run |
|---|---|
| see what a file holds as lines of text: cells with their saved results, names, filters, hidden rows and columns, validation rules, links, scenarios and macros | `dnacalc text book.xlsx` |
| read cells, calculated now | `dnacalc get book.xlsx A1 'My Sheet'!B2 --json` |
| change cells and save a new file | `dnacalc set book.xlsx B2 1200 C2 '=B2*1.15' --out new.xlsx --json` |
| keep the macros of a workbook | end the `--out` name in `.xlsm`: an `.xlsx` holds none, and the report then says `macros_left_out` |
| calculate a file that a script wrote | `dnacalc recalc book.xlsx --out book.xlsx` |
| check a file's saved values | `dnacalc diff book.xlsx` |
| make a PDF or a picture | `dnacalc print book.xlsx --out book.pdf` |
| show a list as a board of cards in lanes, or suggest another view | `dnacalc view list book.xlsx`, `dnacalc view set book.xlsx board.json --out new.xlsx --json`; read <https://dnacalc.com/help/board/index.md> and <https://dnacalc.com/help/views/index.md> first |
| run a macro | `dnacalc run book.xlsm --macro Module1.Update --macro-level guarded --out new.xlsm --json` |

## Rules

- A cell without a sheet name is on the first sheet. Quote a sheet name with spaces for the shell too: `"'My Sheet'!B2"`.
- `set` takes each entry as a person types it: `=SUM(A1:A9)` is a formula, `12%` a percentage, `'007` text. Formulas are always in English,
  with commas between arguments and a point in numbers. `--locale de-DE` changes how a typed number or date is read and how results are
  shown, not how a formula is written: `=SUM(1,5)` has two arguments there too.
- Without `--locale` these commands read and show numbers as in US English, whatever the computer's own region is, so that a script gives
  the same result everywhere. `dnacalc tui` follows the computer's region. Give both the same `--locale` when a person works in one and you in the other.
- Without `--out` nothing is saved. Write to a new file, look at the result, and then replace the original if you were asked to.
- Files written by openpyxl or similar libraries hold formulas without values. Run `recalc` on them before anything reads the values.
- Exit code 0: done. 1: done, but some cells differ or could not be calculated; `dnacalc diff book.xlsx --json` names
  them. 2: refused, with the reason.
- `diff` compares every cell that a formula fills. A formula whose result spills counts once, and `spilled` names its cells that differ.
- `refused` counts formulas that DNA Calc does not calculate. Report them. Do not write a value of your own in their place.
- Macros are off. Turn them on with `--macro-level guarded` only when the task needs the macro and the user trusts the file.
- After a change, `get` the cells that depend on it and tell the user their old and new values.

## Workbooks in Git

This shows the changes of a workbook cell by cell in `git diff`, `git log -p` and `git show`:

```sh
git config --global diff.dnacalc.textconv "dnacalc text"
echo '*.xls[xmb] diff=dnacalc' >> .gitattributes
```

Colors, fonts, number formats, conditional formats, charts, pictures, comments and page setup are not in these lines, so two files with the
same lines can still look or print differently. The workbook's text table can also keep a text that no cell uses any more.
Before a workbook with something confidential goes out, write what may be seen to a new file.

Where git still says "Binary files differ", it runs no such programs. Compare the two texts yourself:

```sh
git show HEAD:book.xlsx > old.xlsx
diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)
```

## More than cells

`dnacalc text` lists the code of the macros, so the Git comparison above shows it too; no command changes it. For VBA, for views of a workbook, for how one Excel function behaves, and for
working in the workbook a person has open, read <https://dnacalc.com/help/agents/index.md>. It says which tool does what.
