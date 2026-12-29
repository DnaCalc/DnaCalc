# Does a grouped or indirect 3-D reference still count all three cells?

**Answered · 2026-12-29 · Excel for Windows 16.0.20729**

The [recording](../../../../crates/calc-host/tests/fixtures/engine/spanwrap-functions/excel.json) gives **0 for a directly parenthesized reference** in A1 and 3 for every name in A2:A5, including `(Region)` and `Alias`. A6, the direct reference without parentheses, gives 3. The direct zero was correct. Track the lost counts through names with [named-span](../named-span.md), not as additional findings. See the [answer](../../codex-answers.md#excel-questionsspan-wrappersmd) and [workbook](../../../../crates/calc-host/tests/fixtures/engine/spanwrap-functions/scenario.json).

Use four worksheets in order: Grid, North, Mid, South. Set B2 on North, Mid and South to 3, 7 and 11 respectively. Create workbook names `Region` referring to `=North:South!$B$2` and `Alias` referring to `=Region`.

Enter these on Grid. Record acceptance, stored formula and result after full calculation and again after saving and reopening. Check the names' stored definitions too.

| Formula | DNA Calc |
|---|---:|
| `=COUNT(North:South!$B$2)` | 3 |
| `=COUNT(Region)` | 3 |
| `=COUNT((North:South!$B$2))` | 0 |
| `=COUNT((Region))` | 0 |
| `=COUNT(Alias)` | 0 |

**Prediction:** all five return 3 if the grouped reference and the second name pass the same reference through. Does Excel instead disallow any of these forms, reduce them to a value, or return zero? The [recording](../../../../crates/calc-host/tests/fixtures/engine/creator-span-named/excel.json) covers the simple name. [Microsoft's example](https://support.microsoft.com/en-us/excel/functions/sheets-function) does not settle what happens with the extra grouping or name.

Observed on `ef08af54e` through workbook scenarios and imported XLSX. There is only **one address** in the name here, unlike the [proven two-endpoint case](../named-span.md). Do not count these as additional defects without evidence.
