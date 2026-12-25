---
name: dnacalc
description: Read, change, recalculate, compare or print Excel workbooks (.xlsx, .xlsm, .xlsb) from the command line with dnacalc, without Excel or a window. Use when a task names an Excel file, asks what a cell or formula gives, or needs a workbook's values to be current after a change.
---

# Excel workbooks with dnacalc

`dnacalc` opens a workbook with DNA Calc's own calculation engine. Every command takes `--json` for one JSON document on standard
output. `dnacalc --help` lists all options.

| To | Run |
|---|---|
| see everything a file holds, one line a cell | `dnacalc text book.xlsx` |
| read cells, calculated now | `dnacalc get book.xlsx A1 'My Sheet'!B2 --json` |
| change cells and save a new file | `dnacalc set book.xlsx B2 1200 C2 '=B2*1.15' --out new.xlsx --json` |
| calculate a file that a script wrote | `dnacalc recalc book.xlsx --out book.xlsx` |
| check a file's saved values | `dnacalc diff book.xlsx` |
| make a PDF or a picture | `dnacalc print book.xlsx --out book.pdf` |
| run a macro | `dnacalc run book.xlsm --macro Module1.Update --macro-level guarded --out new.xlsm --json` |

## Rules

- A cell without a sheet name is on the first sheet. Quote a sheet name with spaces for the shell too: `"'My Sheet'!B2"`.
- `set` takes each entry as a person types it: `=SUM(A1:A9)` is a formula, `12%` a percentage, `'007` text. Formulas are in English with
  commas, unless `--locale` says otherwise.
- Without `--out` nothing is saved. Write to a new file, look at the result, and then replace the original if you were asked to.
- Files written by openpyxl or similar libraries hold formulas without values. Run `recalc` on them before anything reads the values.
- Exit code 0: done. 1: done, but some cells differ or could not be calculated; `dnacalc diff book.xlsx --json` names
  them. 2: refused, with the reason.
- `refused` counts formulas that DNA Calc does not calculate. Report them. Do not write a value of your own in their place.
- Macros are off. Turn them on with `--macro-level guarded` only when the task needs the macro and the user trusts the file.
- After a change, `get` the cells that depend on it and tell the user their old and new values.

## Workbooks in Git

This shows the changes of a workbook cell by cell in `git diff`, `git log -p` and `git show`:

```sh
git config --global diff.dnacalc.textconv "dnacalc text"
echo '*.xls[xmb] diff=dnacalc' >> .gitattributes
```

Where git still says "Binary files differ", it runs no such programs. Compare the two texts yourself:

```sh
git show HEAD:book.xlsx > old.xlsx
diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)
```

## More than cells

`dnacalc` runs macros and does not show or change their code. For VBA, for views of a workbook, for how one Excel function behaves, and for
working in the workbook a person has open, read <https://dnacalc.com/help/agents/index.md>. It says which tool does what.
