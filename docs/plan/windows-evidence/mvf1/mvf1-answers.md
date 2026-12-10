# mvf1 Windows answers (vbe2, 2026-12-10 20:00)

## W1 (dc-kkbny): ThemeColor 1 is white, 2 is black
Excel 16.0, build 20625, PID 38432; a new .xlsm with the default Office theme (2023, Aptos). Interior and Font always read the same Color. VBA's Color is BGR; the hex here is RGB.
| ThemeColor | Color printed | RGB | the theme's name for it | saved `theme=` (fgColor; font color) |
| --- | --- | --- | --- | --- |
| **1** (xlThemeColorDark1) | 16777215 | FFFFFF | **lt1** | **0**; 0 |
| **2** (xlThemeColorLight1) | 0 | 000000 | **dk1** | **1**; 1 |
| **3** | 15263976 | E8E8E8 | **lt2** | **2** |
| **4** | 4270094 | 0E2841 | **dk2** | **3** |
| 5 to 10 | 8544277, 3305961, 2386713, 13999631, 9644960, 3057486 | 156082, E97132, 196B24, 0F9ED5, A02B93, 4EA72E | accent1 to accent6 | 4 to 9 |
| 11, 12 | 8812614, 8216726 | 467886, 96607D | hlink, folHlink | 10, 11 |

**So VBA's ThemeColor n is SpreadsheetML's theme="n-1", and both count light before dark**, while the theme file lists dk1, lt1, dk2, lt2. If we save light for dark, this is the swap. ThisWorkbook.Theme.ThemeColorScheme.Colors(1 to 4) is the other way round: 0, 16777215, 4270094, 15263976 (dk1, lt1, dk2, lt2).

The other lines:
| printed | Color | RGB | saved |
| --- | --- | --- | --- |
| white -15% | 14277081, **TintAndShade reads -0.14996795556505** | D9D9D9 | `<fgColor theme="0" tint="-0.14996795556505021"/>` |
| accent1 +40% | 14791492 | 44B3E1 | `<fgColor theme="4" tint="0.39994506668294322"/>` |
| black +25% | 4210752 | 404040 | `<fgColor theme="1" tint="0.249977111117893"/>` |
| untouched (H40) | **Font.ThemeColor 2**, Color 0 | 000000 | font 0: `<color theme="1"/>` |

**A tint is kept as a whole number of 32767ths, cut off towards 0**: -0.149998474074526 x 32767 is just under 4915 in size, so 4914/32767 = -0.14996795556505; 0.399975585192419 becomes 13105/32767.

Saved: A1 `<fgColor theme="0"/>`, A2 `<fgColor theme="1"/>`, each with patternType="solid" and `<bgColor indexed="64"/>`; B1 font `<color theme="0"/>`; **B2 keeps font 0, the default font** (`<color theme="1"/>`): putting 2 on a default font changes nothing.

Extra:
- An untouched Interior.ThemeColor reads **-4142** (Long, xlNone), Color 16777215, ColorIndex -4142. Font: ThemeColor 2, ColorIndex 1. TintAndShade 0 for both.
- Interior.ThemeColor 0 and 13 raise **9 Subscript out of range** and change nothing. Setting it makes Pattern xlSolid (1). Borders and Tab.ThemeColor give the same colours.
- Every theme colour at 18 tints: mvf1/tints.txt, the RGB that Interior.Color gives.

## W2 (mvr1 finding 6): the order of events when a workbook opens (2026-12-10 20:45)
Excel 16.0, build 20625. A person's open: a new Excel started on the file, as the shell does it (no automation; Application.UserControl True; PIDs 43860, 37676). VBAWarnings is 1 on this PC, so nothing was asked.
| | column A |
| --- | --- |
| **a person's open** | **Workbook_Open > Workbook_Activate > WindowActivate W2.xlsm > Auto_Open** |
| Workbooks.Open in another workbook's macro | Workbook_Open > Workbook_Activate > WindowActivate W2.xlsm (**no Auto_Open**) |
| then .RunAutoMacros xlAutoOpen | Auto_Open |

**SheetActivate (and Worksheet_Activate) does not run on opening**, in any of them.
Extra, W2x.xlsm: every event of the workbook, with =NOW() on its first sheet.
| | events |
| --- | --- |
| a person's open | Workbook_Open > Workbook_Activate > Workbook_WindowActivate > Worksheet_Calculate > Workbook_SheetCalculate Sheet1 > Auto_Open (ActiveSheet Sheet1) |
| Workbooks.Open in a macro | Workbook_Open > Workbook_Activate > Workbook_WindowActivate > Worksheet_Calculate > Workbook_SheetCalculate, **the last two twice** |
| another workbook activated; back again | Workbook_WindowDeactivate > Workbook_Deactivate; Workbook_Activate > Workbook_WindowActivate |
| Close False, in a macro or from outside | Workbook_BeforeClose > Workbook_WindowDeactivate > Workbook_Deactivate (no Auto_Close) |
| RunAutoMacros xlAutoClose, then Close | Auto_Close > Workbook_BeforeClose > Workbook_WindowDeactivate > Workbook_Deactivate |
| opened with EnableEvents False | none |

A person closing it (Auto_Close): not observed yet.

## W3 (mvr1 finding 4): what SpecialCells(xlCellTypeLastCell) and UsedRange count
A1 = 1 on a fresh sheet each time. "Last again" is SpecialCells read again after UsedRange (which refreshes it: mac1 34).
| case | last | UsedRange | last again |
| --- | --- | --- | --- |
| **a) C10 yellow** | **C10** | **A1:C10** | C10 |
| **b) row 12 bold** | **A12** | **A1:A12** | A12 |
| **c) column E yellow** | **E1** | **A1:E1** | E1 |
| **d) row 15 height 30** | **A15** | **A1:A15** | A15 |
| **e) C10 yellow, then ClearFormats** | **C10 (stale)** | **A1** | **A1** |
| **f) a, reopened** | C10 | A1:C10 | |
| b, c, d reopened | A12; E1; A15 | A1:A12; A1:E1; A1:A15 | |

**A formatted row counts down to its row but only column A; a formatted column counts across to its column but only row 1.**
Extra:
| counts | last, UsedRange |
| --- | --- |
| D8 with a number format, Locked = False, the style Comma, a note, `=""`, an apostrophe, or a hyperlink whose text was cleared | D8, A1:D8 |
| D8:F9 merged | **D8:F9** (the last cell is the whole merged area), A1:F9 |
| D8 =SEQUENCE(3) | D10, A1:D10 |
| row 9 hidden | **A8**, A1:A9: UsedRange counts the hidden row, the last cell is never in a hidden row or column |
| rows 4:5 grouped | A6, A1:A5; then A5; reopened A6, A1:A5 |

| does not count (last A1, UsedRange A1) |
| --- |
| a column's width alone; D8 with validation only, or a conditional format only; a shape over D8; every cell in Arial |

Column H hidden: UsedRange A1, and the last cell reads **G1** (A1 when read again; G1 again after reopening). A value typed and cleared, a row deleted, or a height put back by UseStandardHeight: stale until UsedRange is read, then A1.

## W4 (mvr1 finding 3): AutoFilter on a protected sheet
A1:B4, cells unlocked.
| | Err | after |
| --- | --- | --- |
| a) UserInterfaceOnly: turn on; criterion "x"; turn off | **0; 0; 0** | filter on; row 3 hidden; filter off |
| b) filter on, **AllowFiltering:=True**: criterion "x" | **1004** | no row hidden |
| b) then turn off; ShowAllData; criterion cleared | 1004; 1004; 1004 | |
| c) without AllowFiltering | **1004** | no row hidden |
| extra: c with EnableAutoFilter = True | 1004 | |
| extra: EnableAutoFilter = True and UserInterfaceOnly | 0 | row 3 hidden |

**So AllowFiltering does not let a macro filter; only UserInterfaceOnly (or no protection) does.** AllowFiltering is for the person's drop-down arrows.
The text: `You cannot use this command on a protected sheet. To use this command, you must first unprotect the sheet (Review tab, Protect group, Unprotect Sheet button). You may be prompted for a password.`; ShowAllData: `Method 'ShowAllData' of object '_Worksheet' failed`.
The same for 156 kinds of edit under 37 kinds of protection: mvf1-protection.md and protection-matrix.tsv.
