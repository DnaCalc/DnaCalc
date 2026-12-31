# After copying a timetable, the form books eight pupils on a closed day and bills 1,800

**High · invalid booking and wrong saved fees.** A school can take a booking on a day it explicitly blocks. Even after reopening, Circle Invalid Data misses it. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [lesson32.xlsx](cases/lesson32.xlsx). On Lessons select D17. [I7 lists 15 February 2027 as closed](cases/beforeclass32b.png). February has eight lessons worth 6,463.50. The first eight rows of lessons were copied with Ctrl+C from A2:G9 to A10 and given February dates and new session codes.
2. Choose App → Schedule. Enter [T09, Booked, Drama, 2/15/2027 and 8](cases/register32b.png) for Session, Status, Class, Day and Pupils. Click Submit once. Open Income.
3. Switch to Grid. Select D18. Choose File → Save As. Open [the download](cases/accepted32b.xlsx) in a fresh session and choose Data → Data Validation → Circle Invalid Data. Check D18:G18 and J11:J14.

**Observed.** The form [confirms row 17](cases/submitted32a.png) and its two lists become plain text fields. [Income reports one clash](cases/bills32a.png) and February fees of 8,263.50. [After reopening](cases/reclass32b.png), G18 says Closed, yet D18 has no circle. The table has grown to row 18. All four validation rules end at row 17.

**Expected.** The entry form section of `docs/design/front-end/MINI_APPS.md` says fields with validation and Ignore blank off are required and a refused entry stays in the form without adding a row. Every date in the table has the same Stop rule relative to its row. It requires a weekday absent from I7:I8. The form should refuse this day, leaving February at 6,463.50 and all fees at 12,927. Instead it adds 8 × 225 = 1,800. In a separate fresh open, typing the same date in D17 [was refused](cases/lastday32.png).

**Frequency.** 2/2 fresh starts through saving, fresh reopening and resaving. Undo in the first run removed the booking and restored zero clashes. Redo brought back the fee and clash.

**Control.** The copy left one rule on D2:D9 and another on D10:D17. The first uses `=AND(ISNUMBER(D2),WEEKDAY(D2,2)<=5,COUNTIF($I$7:$I$8,D2)=0)`. The second uses D10 in place of D2. In [oneday32.xlsx](cases/oneday32.xlsx) I cleared those two ranges' validation separately and applied that first rule once to D2:D17. Repeating the entry in a fresh open [marked Day required and refused 15 February](cases/submitted32c.png). Changing only Day to 2/26/2027 worked. [On reopening](cases/good32.png) the fee was 1,800, clashes were zero and the rule covered D18.
