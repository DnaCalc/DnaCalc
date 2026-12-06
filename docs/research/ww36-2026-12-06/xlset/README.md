# xlSet (16387) from the original calc-xll-fixture, Excel 16.0.20625, two agreeing fresh trials (38/38 rows equal)

Build/CPU: 16.0 20625 AMD Ryzen 7 4800H with Radeon Graphics. Fixture SHA-256 in fixture.sha256 (x86_64-pc-windows-msvc debug). Excel12 result is `code kind payload` (code 0 = xlretSuccess, 32 = xlretFailed; kind 4 = bool, 16 = error).

| case | mode | Excel12 | cells changed immediately | cells changed only after Calculate |
|---|---|---|---|---|
| one-cell number | auto | 0 4 true 4 | E1, B2, E2 |  |
| rect number | auto | 0 4 true 4 | E1, B2, C2, E2, B3, C3 |  |
| omitted value | auto | 0 4 true 4 | E1, B2, E2 |  |
| explicit missing value | auto | 0 4 true 4 | E1, B2, E2 |  |
| text formula-like | auto | 0 4 true 4 | E1, B2, E2 |  |
| text plain | auto | 0 4 true 4 | E1, B2, E2 |  |
| bool | auto | 0 4 true 4 | E1, B2, E2 |  |
| error #N/A | auto | 0 4 true 4 | E1, B2, E2 |  |
| row vector into 1x3 | auto | 0 4 true 4 | A6, B6, C6 |  |
| col vector into 3x1 | auto | 0 4 true 4 | E1, A5, A6 |  |
| 2x2 into 3x3 | auto | 0 4 true 4 | E1, A4, B4, C4, A5, B5, C5, A6, B6, C6 |  |
| 3x3 into 1x2 oversized | auto | 0 4 true 4 | A1, B1, E1 |  |
| 2x2 with nil element into 2x2 | auto | 0 4 true 4 | A1, B1, E1, A2, B2, E2 |  |
| disjoint mref scalar | auto | 32 16 15 16 |  |  |
| target intersects CSE G2 | auto | 32 16 15 16 |  |  |
| target intersects spill I2 | auto | 32 16 15 16 |  |  |
| target dependent cell E2 (formula) | auto | 0 4 true 4 | E2 |  |
| target text-format A1 number | auto | 0 4 true 4 | A1, E1 |  |
| protected cell | auto | 32 16 15 16 |  |  |
| one-cell number | manual | 0 4 true 4 | B2 | E1, E2 |
| rect number | manual | 0 4 true 4 | B2, C2, B3, C3 | E1, E2 |
| omitted value | manual | 0 4 true 4 | B2 | E1, E2 |
| explicit missing value | manual | 0 4 true 4 | B2 | E1, E2 |
| text formula-like | manual | 0 4 true 4 | B2 | E1, E2 |
| text plain | manual | 0 4 true 4 | B2 | E1, E2 |
| bool | manual | 0 4 true 4 | B2 | E1, E2 |
| error #N/A | manual | 0 4 true 4 | B2 | E1, E2 |
| row vector into 1x3 | manual | 0 4 true 4 | A6, B6, C6 |  |
| col vector into 3x1 | manual | 0 4 true 4 | A5, A6 | E1 |
| 2x2 into 3x3 | manual | 0 4 true 4 | A4, B4, C4, A5, B5, C5, A6, B6, C6 | E1 |
| 3x3 into 1x2 oversized | manual | 0 4 true 4 | A1, B1 | E1 |
| 2x2 with nil element into 2x2 | manual | 0 4 true 4 | A1, B1, A2, B2 | E1, E2 |
| disjoint mref scalar | manual | 32 16 15 16 |  |  |
| target intersects CSE G2 | manual | 32 16 15 16 |  |  |
| target intersects spill I2 | manual | 32 16 15 16 |  |  |
| target dependent cell E2 (formula) | manual | 0 4 true 4 | E2 |  |
| target text-format A1 number | manual | 0 4 true 4 | A1 | E1 |
| protected cell | manual | 32 16 15 16 |  |  |

Failures (code 32, error 15 = #VALUE!): disjoint multi-area target, target inside the CSE array G1:G3 (G2), target inside the dynamic spill (I2), protected sheet. None changed the sheet. Omitted value and explicit missing both clear the cell contents and keep its number format. Text `=1+1` is stored as text. A 2x2 array into a 3x3 target fills the surplus with #N/A; a 3x3 array into a 1x2 target writes the first row-major part into the target only. nil elements leave an empty cell. xlSet writes values and keeps number formats; dependents recalculate at once in automatic mode and only at the next Calculate in manual mode.

Not done (owner dc-17spk.17): Undo state, Change/Calculate event order, macro vs formula UDF vs # UDF entry, and the remaining C2 commands (xlcFormulaArray ordinal not known to this lane; fixture allowlist now has 118 ALERT, 167, 354 and intl/prompt flag words).