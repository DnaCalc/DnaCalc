# The same 493 questions under nine Windows regions

Excel 16.0.20625, 2026-12-23, for dc-g0n31, dc-dmyvi and the CalcFunc sweep. English display language throughout.
The questions are in `battery.ps1`: 161 formulas, 83 texts each through VALUE, DATEVALUE and TIMEVALUE, and 83 texts entered as a
person of that region would type them (`FormulaLocal`).

- `regions.tsv`: every answer under en-ZA (this PC's own), en-US, en-GB, en-IN, ja-JP, de-CH, de-DE, fr-FR and tr-TR.
  `region-values.tsv`: what Excel says of each region.
- `separators.tsv`: the same questions under en-ZA with other separators set in Excel's options (Advanced, Use system separators off).

## How it was asked

A running Excel does not take a new region, not even when told of the change. So `one.ps1` gives the account another region, starts its
own Excel, and puts every value back once that Excel has answered its first questions (12 to 32 seconds). The registry change is made
by a process outside the Claude app, because the app has a private copy of the registry. Do not run it while the Excel service may
start an Excel. The scripts name folders of the PC they ran on.

- `number_format` is not always US English here: under ja-JP, de-CH, de-DE, fr-FR and tr-TR `Range.NumberFormat` returned local codes
  (`TT.MM.JJJJ`, `Standard`). Compare values, types and texts, and formats only within one region.
- Setting `NumberFormat = "m/d/yyyy"` from PowerShell failed under tr-TR until the call was made with LCID 1033, as VBA does.
- Dates without a year are read in 2026 where the answer needs a year.

## Findings

Entries (rows `entry`):

| Entry | en-ZA, ja-JP (y/m/d) | en-US (m/d/y) | en-GB, en-IN, fr-FR (d/m/y) | de-DE, de-CH, tr-TR (d.m.y) |
|---|---|---|---|---|
| `13/2` | 13 Feb | **text** | 13 Feb | 13 Feb |
| `2020/1`, `2020-01` | Jan 2020 | **text** | text | text |
| `2/13` | 13 Feb | 13 Feb | Feb 2013 | Feb 2013 |
| `31/4` | Apr 1931 | text | text | text |
| `1/2/2020` | text | 2 Jan | 1 Feb | 1 Feb |
| `1/2020` | text | Jan 2020 | Jan 2020 | Jan 2020 |
| `1.2.2020` | text | text | text | 1 Feb 2020 |
| `2020-01-02` | 2 Jan 2020 | 2 Jan 2020 | 2 Jan 2020 | 2 Jan 2020 |

- **Dates with a dot** need a region whose date separator is a dot. `1.5` is then 1 May, except in de-CH, where the dot is also the
  decimal point: there the entry and VALUE give 1.5, and DATEVALUE gives 1 May.
- **Month names** are the region's: `1 Mar` is text in German and Japanese, `3 avril 2026` a date only in French, `1. Mai 2020` only in
  German. `Mar 1` is 1 March in en-ZA and en-US, and March 2001 in en-GB, en-IN, fr-FR and tr-TR. `March 1, 2020` is a date only in en-US.
- **Currency entries** take only the region's own symbol. Where it follows the number, `5 €` gives the format `#.##0 €;[Red]-#.##0 €`
  (de-DE) and `# ##0 €;[Red]-# ##0 €` (fr-FR), as shown in local codes. Not asked: the spaced symbols of en-IN and de-CH, or ₺.
- **Grouping** `1,23,456` is a number only in en-IN, where `#,##0` also shows 12345678.9 as `1,23,45,679` and FIXED and DOLLAR group so.
  de-CH reads neither `1,234` nor `1 234`.
- **Fractions of a second** use the decimal separator, yet de-CH, with a point, reads neither `22:30:15.5` nor `22:30:15,5`.

Functions:

- **TEXT's format text is in the region's letters.** `d mmmm yyyy` gives `d 00 yyyy` in German, `d décembre yyyy` in French and
  `0 mmmm 2025` in Turkish. `TT.MM.JJJJ` and `jj/mm/aaaa` work in German and French. `General` is #VALUE! in ja-JP, de-CH, de-DE and
  fr-FR; `Standard` works in German and French. Group and decimal characters follow the region too: `#,##0.00` of 1234.5 is
  `1234,5000` in de-DE.
- **DOLLAR and USDOLLAR** both use the region's currency, position, spacing and negative form: `($1,234.57)`, `-£1,234.57`,
  `₹ -1,234.57`, `CHF -1’234.57`, `-1.234,57 €`, `-₺1.234,57`. `DOLLAR(-0.004)` keeps its negative form everywhere, FIXED does not.
- **A number turned into text** has the region's decimal separator, in `&`, LEFT, FIND, SUBSTITUTE, EXACT, REPT, TEXTJOIN, CONCAT,
  VALUETOTEXT and COMPLEX. Criteria (`">1,5"`), database functions and the IM functions read numbers the same way.
- **ARRAYTOTEXT and FORMULATEXT** write local formulas: `{1,5\2,5;3\4}` and `=SUM(1,5;{1,5\2;3\4})` in de-DE, fr-FR and tr-TR;
  de-CH has `;` between arguments and keeps `,` between columns.
- **Turkish** changes case and comparison: UPPER("i") is İ, LOWER("I") is ı, `"i"="I"` is FALSE, `"I"="ı"` is TRUE, SEARCH("i","XI")
  is #VALUE!, and SORT puts ı before i.
- **CELL("format")** depends on the region for the same built-in formats: a date is D4 in the English regions and ja-JP, and D1 in German, French
  and Turkish; the currency format is `F2-`, `C2-` or `,2-`.
