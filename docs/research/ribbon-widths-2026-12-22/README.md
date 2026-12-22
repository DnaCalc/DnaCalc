# How Excel's ribbon folds, its Quick Access key tips and its object tabs

Excel 16.0.20625, 64-bit, English, 100 % scale, default ribbon, read through UI Automation on a private desktop on
2026-12-22 for dc-sei2d and dc-sun2w. The window was narrowed from 2600 to 440 px, 8 px at a time on Home and 16 px on
Insert, Formulas and Data. No ribbon or toolbar setting was changed.

- `widths.jsonl`: one line each time something on a tab changed: `tab`, `width` (the first width measured with it), and
  `rows` of `[depth, class, name, [x, y, width, height], key tip, off screen]`. Depth 0 is a group.
- `widths-and-toolbar.ps1`, `folded-group-and-tabs.ps1`: the jobs.

## The rule

**A group steps down as soon as the groups together are wider than the window less 134 px.** This one number fits all
55 steps measured on the four tabs. One group takes one step at a time, in a fixed order for each tab, and a group
may step again before others have stepped once. Only as much is given up as is needed.

This Excel had two more groups of installed add-ins at the end of Home, 125 px together. They are left out of the
tables and of `widths.jsonl`. The widths in the first column of Home are as measured, with them; the second column is
computed for a Home tab without them (125 px less). `Add-ins` (62 px) is Excel's own group. The other tabs had no such groups.

## Home, in order

| Measured | Without the two | Group | Width | What changes |
|---:|---:|---|---|---|
| 1744 | 1619 | Clipboard | 170 to 108 | Cut, Copy and Format Painter lose their captions; Paste stays large |
| 1680 | 1555 | Editing | 214 to 156 | AutoSum, Fill and Clear lose their captions; Sort & Filter and Find & Select stay large |
| 1624 | 1499 | Cells | 146 to 105 | Insert, Delete, Format: from large to small with captions, one below the other |
| 1576 | 1451 | Alignment | 301 to 205 | Wrap Text and Merge & Center lose their captions |
| 1480 | 1355 | Styles | 195 to 183 | the three buttons: from large to small with captions, one below the other |
| 1472 | 1347 | Number | 162 to 107 | three rows in place of two; the format box goes from 146 to 91 px |
| 1416 | 1291 | Editing | 156 to 106 | Sort & Filter and Find & Select small, without captions |
| 1368 | 1243 | Alignment | 205 to 142 | three rows in place of two |
| 1304 | 1179 | Font | 236 to 162 | three rows in place of two; the font box goes from 123 to 101 px |
| 1232 | 1107 | Editing | 106 to 55 | one button |
| 1176 | 1051 | Cells | 105 to 55 | one button |
| 1128 | 1003 | Number | 107 to 61 | one button |
| 1080 | 955 | Alignment | 142 to 73 | one button |
| 1016 | 891 | Font | 162 to 55 | one button |
| 904 | 779 | Clipboard | 108 to 69 | one button |

Styles never becomes one button: it stays three small buttons with captions. Below the last step nothing gives way any
more, and the groups at the end run off the window.

At the widths asked for, with the two add-in groups present (full / reduced / one button):

| Window | Full | Reduced | One button |
|---:|---|---|---|
| 1920 | all | | |
| 1600 | Font, Alignment, Number, Styles | Clipboard, Editing, Cells | |
| 1366 | Font | Clipboard, Editing (all small), Cells, Alignment (three rows), Styles, Number | |
| 1280 | | Clipboard, Font, Alignment, Number, Styles, Cells, Editing | |
| 1024 | | Clipboard, Font, Styles | Alignment, Number, Cells, Editing |
| 800 | | Styles | Clipboard, Font, Alignment, Number, Cells, Editing |

## Insert, in order

| Width | Group | Width of the group | What changes |
|---:|---|---|---|
| 1816 | Text | 262 to 244 | WordArt, Signature Line, Object: small with captions |
| 1800 | Illustrations | 264 to 215 | Pictures, Shapes, Icons: small with captions |
| 1800 | Symbols | 113 to 119 | Equation, Symbol: small with captions; it gets wider |
| 1752 | Text | 244 to 161 | the same three without captions |
| 1672 | Text | 161 to 55 | one button |
| 1560 | Symbols | 119 to 62 | one button |
| 1512 | Illustrations | 215 to 78 | one button |
| 1368 | Filters | 110 to 94 | Slicer, Timeline: small with captions |
| 1352 | Sparklines | 151 to 97 | Line, Column, Win/Loss: small with captions |
| 1304 | Filters | 94 to 55 | one button |
| 1256 | Sparklines | 97 to 70 | one button |
| 1240 | Tables | 250 to 55 | one button, at once |

Controls, Charts, Links and Comments never change.

## Formulas, in order

| Width | Group | Width of the group | What changes |
|---:|---|---|---|
| 1592 | Calculation | 195 to 106 | Calculate Now and Calculate Sheet lose their captions |
| 1512 | Function Library | 555 to 534 | Recently Used to More Functions: small with captions; Insert Function and AutoSum stay large |
| 1496 | Formula Auditing | 352 to 266 | Show Formulas, Error Checking, Evaluate Formula lose their captions |
| 1400 | Defined Names | 215 to 65 | one button, at once |
| 1256 | Formula Auditing | 266 to 74 | one button |
| 1064 | Function Library | 534 to 64 | one button |
| 584 | Python | 156 to 55 | one button |

## Data, in order

| Width | Group | Width of the group | What changes |
|---:|---|---|---|
| 1896 | Data Tools | 409 to 311 | its large buttons: small with captions |
| 1800 | Data Types | 275 to 199 | the gallery gets narrower |
| 1720 | Outline | 187 to 145 | Group, Ungroup, Subtotal: small with captions |
| 1672 | Data Tools | 311 to 160 | no captions |
| 1528 | Outline | 145 to 56 | one button |
| 1432 | Get & Transform Data | 333 to 126 | no captions, Get Data stays large |
| 1240 | Queries & Connections | 216 to 124 | no captions, Refresh All stays large |
| 1096 | Sort & Filter | 226 to 165 | Clear, Reapply, Advanced lose their captions |
| 1048 | Data Tools | 160 to 56 | one button |
| 936 | Forecast | 124 to 61 | one button |
| 872 | Sort & Filter | 165 to 55 | one button |
| 760 | Data Types | 199 to 61 | one button |

Between these steps, below 1240 px, Queries & Connections takes any width from 85 to 124 px, whatever is left over.

## A group that is one button

- Its key tip is the group's own: Alt, H, then ZL Clipboard, ZF Font, ZA Alignment, ZN Number, ZC Cells, ZE Editing.
- It opens the whole group in a window right below the ribbon, at its full size (Font: 236 by 96 px).
- The controls in it keep their own key tips (Bold is still Alt, H, 1). Whether typing Alt, H, 1 works while the group is
  closed was not tried.
- **It closes when a command runs**: Bold made the cell bold and closed the group.

## Tabs of selected objects

- Clicking a chart, a shape or a table cell adds its tabs (Chart Design and Format; Shape Format; Table Design) after
  Help, and **the open tab stays the one that was open**.
- With Chart Design open, clicking a cell takes the tabs away and opens the tab that was open before (Home).
- Clicking the chart again leaves Home open: Excel did not go back to Chart Design.
- These were mouse messages sent to the grid. Not tried: a chart or table just inserted from the ribbon, and double-clicking.

## Quick Access Toolbar

- Key tips: Alt with 1 to 9 for the first nine, then **09, 08, 07, 06, 05, 04, 03, 02, 01, then 0A, 0B, 0C and on** to at
  least 0R (36 commands seen).
- A separator takes no key tip and no digit.
- A workbook's own commands (`documentControls` in the file) stand after the shared ones and go on with the same digits:
  four shared ones took 1 to 4, the workbook's first took 5. In another workbook's window they are not there.
- When the toolbar has no room, the commands at the end go behind a button `More controls`, at the place of the
  Customize button. The commands that still show keep their key tips. At 1200 px 22 of 36 commands showed.
- Shown by default: AutoSave (1), Save (2), Undo (3), Redo (4), above the ribbon in the title bar. This Excel's profile has
  never had its toolbar customized; a profile made new was not looked at.
