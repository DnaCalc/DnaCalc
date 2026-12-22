# The number format Excel gives an entry

Questions for Excel on Windows (dc-lsljd, dc-ye8dd), asked on 2026-12-22 in Excel 16.0.20625.
`job.ps1` asks them in a new workbook, without VBA. It is a job for `tools/excel-session`, which owns
the Excel process:

    submit.ps1 -SessionDirectory <session> -Script job.ps1 -Parameters '{"Result":"<an empty folder>\\result.json"}'

It writes `literals.tsv` (131 texts, one of them twice, each by two routes), `formulas.tsv` (212 formulas,
by Formula and Formula2), `existing.tsv` (366 entries over a format), `formats.xlsx` and `meta.json`. The
97 texts of `../ww35-2026-12-05/typed-entry.tsv` are already answered and are not asked again. No entry was
refused. The job ran twice; only answers that hold the clock differed.

## Reading the answers

- **The region is South Africa (en-ZA)**, and NumberFormat shows it: short date yyyy/MM/dd, short time
  HH:mm, long time HH:mm:ss, decimal point, thousands comma, list comma, currency R. So the built-in date reads `yyyy/mm/dd` where a US machine reads `m/d/yyyy`, and `$5`
  gives `R#,##0;[Red]-R#,##0`. `formats.xlsx` holds what is stored in the file instead: the format ids and codes.
- `Formula` reads a text as US English, `FormulaLocal` by the region above. They differ for 26 texts:
  `$` amounts are numbers only through Formula, `R` amounts only through FormulaLocal, and dates such as 13/2
  and 2020-01 differ too. A person typing in this Excel is FormulaLocal's case.
- In this region the formats that `job.ps1` sets as `m/d/yyyy`, `h:mm`, `m/d/yyyy h:mm`, `d-mmm-yy`, `d-mmm` and
  `$#,##0.00` are custom formats (ids 164 to 171), not the built-in ones. So `=In!A1` in `formulas.tsv` is asked
  over a custom date format; `=TODAY()` and the typed dates give the built-in ids.
- The columns are narrow, so a date often has `########` as Text. That is the width, not the format.
- Dates without a year were read in 2026.
- `formats.xlsx` was saved by Excel; afterwards only the author's name was taken out of its properties.

## The second round

`job2.ps1`, run the same way, asks what the custom formats left open: formulas over cells that hold the built-in
date, time, currency, percentage and fraction formats, which functions pass on the format of what they read,
`1/2` in cells of other formats, and entries on a protected sheet.

## The second round, job2.ps1

Asked the same evening on the same PC and Excel, in the same way. The cells of the sheet In take their formats
from typed texts, and `formats2.xlsx` shows that columns A to P, R and S hold Excel's built-in ids (A date 14, B date
and time 22, C 20, D 18, E and F currency 8 and 6, G 9, H 12, I 15, J 16, K 17, L 21, M 47, N 3, O 4, P 46, R 10,
S 11).

- `formulas2.tsv`: 1,405 formulas through Formula, and 10 through Formula2 with the cell below each.
- `existing2.tsv`: 560 entries over other formats, 13 of them in General cells. `protected.tsv`: 14 entries in a protected sheet.
- No entry was refused. The author's name was taken out of `formats2.xlsx` afterwards.

## Typed signs, pasted and replaced text (dc-g0n31, round three)

Excel 16.0.20625, South African region, asked 2026-12-22. A1 = 7 in the typed cases.

**`typed-signs.tsv`: keys sent to the grid, then Enter.** A number stays a number (`+5`, `-R5`, `-1 1/2`, `+50%`, `- 5`, `+1e3`).
Anything else that starts with + or - becomes a formula, which `Range.Formula` does not do:

| Typed | Formula |
|---|---|
| `+A1`, `-A1`, `+ A1`, `+"a"`, `+sum(a1,1)` | `=+A1`, `=-A1`, `=+ A1`, `=+"a"`, `=+SUM(A1,1)` |
| `+abc`, `-abc` | `=+abc`, `=-abc`: #NAME? |
| `--5`, `+-5`, `--A1` | `=--5`, `=+-5`, `=--A1` |
| `++5`, `-+5`, `+5-3`, `+1/2` | `=+5`, `=-5`, `=5-3`, `=1/2`: a + directly before a number goes |
| `-1/2`, `-(5)`, `+(5)`, `-TRUE` | `=-1/2`, `=-(5)`, `=+(5)`, `=-TRUE` |
| `-1:30` | `=-1:30`, rows 1 to 30 negated: #SPILL! |
| `+2020-01-03` | `=2020-1-3`: 2016 |

`+` and `-` alone stay text. `+1:30` and `+$5` are refused with "There's a problem with this formula." (the message that explains the
apostrophe), `@A1` and `@abc` with "That function isn't valid."; the cell then stays in edit. In a Text cell all stay text. In a `0.00%` cell `-5` is -5%, and `-1:30` becomes `=-1:30%`. `=+A1`
over a date in a General cell takes the date's format.

**`pasted.tsv`: plain text on the clipboard, pasted by `Worksheet.Paste`,** 31 texts over eight formats. It is read like
typing, in the user's region and with the same formats, and `+A1`, `-A1`, `--5` and `-1:30` become formulas. In a Text cell
all stay text. A leading apostrophe stays part of the text (`'50%`).

**`replaced.tsv`: `Range.Replace`.** The new text is read in the user's region and takes the same formats, but like
`FormulaLocal`: `+A1`, `--5` and `-1:30` stay text, and a leading apostrophe is a prefix. A Text cell does not keep
text: `50%` there becomes 0.5 with `0%`, `001` becomes 1, and `=1/2` a formula. A replacement inside `50%` works on the
text `50%`: 5 by 6 gives 60%, and % by nothing gives 50, shown as 5000%.

Not asked: a US region. This would need the PC's region changed.
