# Checking in a cancelled booking with one drag double-books the room and adds 100 to charges

**High · invalid booking saved.** A single Board move changes Status and Room together. It accepts a room that the same Board refuses when the two changes are made separately. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [roombrd11.xlsx](cases/roombrd11.xlsx). On Bookings, M1:M3 show zero conflicts, charges of 800 and 300 checked in. F2:F6 have a custom Stop rule. A booking marked Off is cancelled. Otherwise it may be the only active booking in that room during its time.
2. Select F5 and switch to Board. Check [Status in Lanes, Room in Across and Due in Total](cases/roomprea.png). Drag R04 from **Off / West** straight into the empty **In / East** area in the upper middle.
3. Switch to Grid. Check B5, F5, I5 and M1:M3. Undo once, then Redo once.
4. File → Save As. Open [the download](cases/overlapb.xlsx) in a fresh session. Select F5 and use Data → Data Validation → Circle Invalid Data.
5. For comparison, reopen the starting file fresh. In Board move R04 to In while keeping it in West. Then drag R04 straight up to East in the same In column.

**Observed.** The single drag [checks R04 into East](cases/roommb.png) without warning. Charges rise to 900, including 400 checked in. Undo restores Off and West together with zero conflicts. Redo brings back In and East. After reopening, [Grid circles three room assignments](cases/roomredb.png). R04 has two clashes and R01 and R03 have one each. In step 5 the room change is [refused with “Room already booked”](cases/samewarn.png). The rule is on Room, so changing Status alone is outside this check.

**Expected.** Refuse the combined move and leave both fields alone. East is held for R01 from 23:00 on Dec 31 to 01:00 on Jan 1, then for R03 until 03:00. R04 from 00:30 to 01:30 overlaps each by half an hour. The Board guide in `docs/design/front-end/BOARD.md` describes a card move as entering the lane value in the worksheet row. The Room being entered must pass its rule with the Status being entered in that same move.

**Frequency.** 2/2 fresh starts through Undo, Redo and fresh reopen. Also seen while building the diary. The two-step check and a separate room-only move of R05 to East both refused the room change.
