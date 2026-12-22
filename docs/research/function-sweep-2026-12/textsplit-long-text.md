# TEXTSPLIT and a text longer than a cell holds

Excel 16.0.20625, en-ZA, 2026-12-22, one formula per workbook (49 questions; those on one-cell
results, 16, and two controls are left out). L is `REGEXREPLACE(REPT("a",16384),"a","bb")`, 32,768
UTF-16 units.

| Question | Excel |
|---|---|
| `=COLUMNS(TEXTSPLIT(REGEXREPLACE("c,"&REPT("a",16382)&"c","a","bb"),","))`, 32,767 units | 2 |
| `=COLUMNS(TEXTSPLIT(REGEXREPLACE("c,"&REPT("a",16383),"a","bb"),","))`, 32,768 units | #VALUE! |
| `=COLUMNS(TEXTSPLIT(REGEXREPLACE(REPT("a",8192),"a","😀😀"),","))`, 32,768 units, 16,384 characters | #VALUE! |
| `=ERROR.TYPE(TEXTSPLIT(L,1/0))` | 2 |
| `=ERROR.TYPE(TEXTSPLIT(L,",",#N/A))`, `(L,,#N/A)`, `(L,",",{";",#N/A})` | 7 |
| `=ERROR.TYPE(TEXTSPLIT(L,",",,#N/A))`, `(L,",",,FALSE,#N/A)`, `(L,{",",#N/A})` | 7 |
| `=ERROR.TYPE(TEXTSPLIT(L,",",,FALSE,0,NA()))` | 3 |
| `=TYPE(TEXTSPLIT("solo",L))`, `("solo",",",L)`, pad_with L | 64 |
| `=LEN(TEXTBEFORE(REGEXREPLACE(REPT("a",16384)&",x","a","bb"),","))` | 32768 |
| `=LEN(TEXTAFTER(REGEXREPLACE("x,"&REPT("a",16384),"a","bb"),","))` | 32768 |

So the limit is on the text's UTF-16 units, after every other argument's error except pad_with's.
TEXTBEFORE and TEXTAFTER have none.
