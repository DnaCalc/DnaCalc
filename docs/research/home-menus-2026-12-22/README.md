# What Excel's Home and Page Layout menus make

Excel 16.0.20625, English, Office theme, new workbook, Windows region en-ZA with Excel's own separators `.` and `,`,
2026-12-22, for dc-coi23. Each entry was chosen in the ribbon's menu through UI Automation, and the workbook saved.

- `data-bars-and-color-scales.xlsx`: sheet Bars has one Data Bars entry in each column A to L, sheet Scales one Color
  Scales entry, over the numbers 1 to 10; the tooltip stands in row 12.
- `fill-colors.tsv`: every place of the Fill Color menu with tooltip, theme index as in the object model, tint and color.
- `paper-sizes.txt`: the Size list with the printer Microsoft Print to PDF.

## Data Bars

Two groups, Gradient Fill and Solid Fill, with the same six names and colors in the same order:

| Place | Tooltip | Color |
|---|---|---|
| 1, 7 | Blue Data Bar | 638EC6 |
| 2, 8 | Green Data Bar | 63C384 |
| 3, 9 | Red Data Bar | FF555A |
| 4, 10 | Orange Data Bar | FFB628 |
| 5, 11 | Light Blue Data Bar | 008AEF |
| 6, 12 | Purple Data Bar | D6007B |

- Gradient (1 to 6): `border="1"`, border in the bar's color, negative fill FF0000, negative border FF0000
  (`negativeBarBorderColorSameAsPositive="0"`), axis 000000.
- Solid (7 to 12): `gradient="0"`, no border, negative fill FF0000, axis 000000.
- All: `minLength="0" maxLength="100"`, limits `autoMin` and `autoMax` in the x14 part, `min` and `max` in the plain part.

## Color Scales

The name reads from the highest value down; the file lists the lowest first.

| Place | Tooltip | Lowest | Middle (percentile 50) | Highest |
|---|---|---|---|---|
| 1 | Green - Yellow - Red Color Scale | F8696B | FFEB84 | 63BE7B |
| 2 | Red - Yellow - Green Color Scale | 63BE7B | FFEB84 | F8696B |
| 3 | Green - White - Red Color Scale | F8696B | FCFCFF | 63BE7B |
| 4 | Red - White - Green Color Scale | 63BE7B | FCFCFF | F8696B |
| 5 | Blue - White - Red Color Scale | F8696B | FCFCFF | 5A8AC6 |
| 6 | Red - White - Blue Color Scale | 5A8AC6 | FCFCFF | F8696B |
| 7 | White - Red Color Scale | F8696B | | FCFCFF |
| 8 | Red - White Color Scale | FCFCFF | | F8696B |
| 9 | Green - White Color Scale | FCFCFF | | 63BE7B |
| 10 | White - Green Color Scale | 63BE7B | | FCFCFF |
| 11 | Green - Yellow Color Scale | FFEF9C | | 63BE7B |
| 12 | Yellow - Green Color Scale | 63BE7B | | FFEF9C |

The ends are `min` and `max`. The yellow of the two-color scales is not the yellow of the three-color ones.

## Margins, in points (72 to the inch)

| | Left, right | Top, bottom | Header, footer |
|---|---:|---:|---:|
| Normal, and a new sheet | 50.4 (0.7") | 54 (0.75") | 21.6 (0.3") |
| Wide | 72 (1") | 72 (1") | 36 (0.5") |
| Narrow | 18 (0.25") | 54 (0.75") | 21.6 (0.3") |

Above them stands `Last Custom Margins Setting` once a person has set margins of their own in the dialog.

## Width, Height and Scale

- Scale 80 %, then Width `1 page`: Height stays `Automatic`, Scale shows `100%` and is grey, with its two arrows.
  PageSetup: Zoom False, 1 page wide, tall False.
- Width back to `Automatic`: Scale is live again and shows **100%. The 80 % is lost** (Zoom 100).
- Width `1 page` and Height `2 pages`: Scale grey. Width back to Automatic: still grey, because Height has pages. Height
  back to Automatic too: live, 100 %.
- A sheet with one page and few cells was used. What a grey Scale shows when the fit really shrinks the page was not seen.

## Size

The list comes from the printer. With Microsoft Print to PDF it has 84 entries: Letter, Tabloid, Legal, Statement, Executive, A3, A4,
A5, B4 (JIS), B5 (JIS), envelopes and so on, then `More Paper Sizes...`. UI Automation gives only the names; the
measures in the second line of each entry were not read.

## Format > Default Width

- The dialog's title is `Standard Width`, its one field `Standard column width:`, 8.43 on a new sheet, all selected.
- With 15, all columns without a width of their own become 15. Column B, set to 20 before, stays 20. A hidden
  column stays hidden.

## Tints in the color menus

Five rows under each theme color, from the top. L is lighter, D darker:

| Theme color | Rows |
|---|---|
| Background 1 (white) | D 5, 15, 25, 35, 50 % |
| Text 1 (black) | L 50, 35, 25, 15, 5 % |
| Background 2 (E8E8E8) | D 10, 25, 50, 75, 90 % |
| Text 2 (0E2841) | L 90, 75, 50, 25, 10 % |
| Accents 1 to 6 | L 80, 60, 40 %, D 25, 50 % |

The colors are in `fill-colors.tsv`. Text 2 has other steps than the accents, because it is very dark. The tints Excel
keeps are not round: 5 % is 0.0499893185216834, 80 % is 0.7999816888943144. After the theme colors come the ten standard
colors, then No Fill, then More Colors. This was read for Fill Color; Font Color was not.
