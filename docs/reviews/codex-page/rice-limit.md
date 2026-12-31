# A stock check lets the shop sell 11 bags with only ten left

**High · invalid sale saved.** The App bills 1,485.25 for an order the shop cannot fill. Even after reopening, Circle Invalid Data leaves the order unmarked. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [ration16.xlsx](cases/ration16.xlsx) in a fresh session. On Orders, [L9:L12 show 14 bags of rice, four ordered and ten left](cases/ricein16.png). E2:E6 have a custom Stop rule for positive whole quantities. It adds orders for the product except those marked Void and checks the total against the stock list. The default of 25 applies if the lookup fails.
2. Switch to App → Order. Enter ticket `T06`, status **Open**, zone **Farm**, code **Rice**, units `22`. Submit. After [the refusal](cases/stop16a.png), change only Units to `11` and submit again.
3. Switch to Grid → Orders. Check row 7 and L9:L12. Save As and open [the saved copy](cases/over16b.xlsx) in a fresh session. On Orders, select L9 and use Data → Data Validation → Circle Invalid Data. Check Stock!E5.

**Observed.** The App [confirms row 6](cases/yes16a.png) and adds 11 × 130.25 + 52.50 = 1,485.25 to the bill. After reopening [nothing is circled](cases/audit16a.png). L9:L12 show 14, 15, −1 and FALSE. [Stock shows −1](cases/stk16b.png). The Stop rule still covers E7.

**Expected.** Refuse both attempts, keep the draft and leave stock at ten. The limit in the rule is `IFERROR(XLOOKUP(D2,Stock!$A$2:$A$5,Stock!$B$2:$B$5),25)` for the first row. Rice has a unique match worth 14, as the same lookup in L9 shows. The form behaves as if the limit were 25. Four plus 22 exceeds both limits. Four plus 11 exceeds the actual 14. The App guide in `docs/design/front-end/MINI_APPS.md` says a refused entry stays in the field and adds no row.

**Frequency.** 2/2 fresh opens through submission, save and fresh reopen. In the first run Undo restored the ten bags and Redo returned to −1.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh opens of ration16.xlsx the form refused 22, then accepted 11. In the first run Undo restored ten bags and Redo took stock to −1. [The saved order](cases/over16r39b.xlsx) and [the audit after reopening](cases/audit16r39b.png) show 15 sold against 14 without a circle. Both runs included the audit.

**Single-cell check.** Open [allow16a.xlsx](cases/allow16a.xlsx) fresh. Type 20 in B4, press Enter, select G6 and circle invalid data. Grid accepts 20 against 14. [The identical comparison in G6 says FALSE](cases/refalse16y.png) and B4 has no circle. Reproduced 2/2 through save and fresh reopen. The rule here limits each sale separately. There is no other field being edited, unlike [the two-input case](stock-limit.md).

## Without the default, the same check refuses a valid sale

1. Open [shop16.xlsx](cases/shop16.xlsx) in a fresh session. On Stock, Rice starts at 14 with four sold. On Orders, select E4 and use Data → Data Validation → Circle Invalid Data.
2. Switch to App → Order. Enter ticket `T06`, status **Open**, zone **Farm**, code **Rice**, units `6`. Click Submit. Return to Orders in Grid and check row 7.
3. To isolate the check, open [lit16b.xlsx](cases/lit16b.xlsx) fresh. B2:B4 have a custom Stop rule `=B2<=XLOOKUP(A2,D$2:D$4,E$2:E$4)` starting at B2, with Ignore blank off. Enter `=B4<=XLOOKUP(A4,D$2:D$4,E$2:E$4)` in G6. Select G6 and circle invalid data. Try changing B4 from 6 to 9 with the keyboard. Press Escape after the refusal.

**Observed.** Grid [circles all five quantities](cases/xcircle16b.png). The App [refuses six](cases/xorder16a.png), keeps the draft and leaves row 7 empty. On the small sheet, [G6 says TRUE while B4 is circled](cases/xcheck16a.png). Grid also [refuses 9](cases/xmsg16b.png). This sheet has no table, second worksheet, pending fields or totals in the rule.

**Expected.** The small sheet compares each individual quantity with the maximum for its product. Both 6 and 9 are below 14. Validation and the identical comparison in G6 should agree. The shop rule also checks that quantities are positive whole numbers and total sales excluding void orders stay within stock. Four plus six is ten, leaving four. The new bill should be 6 × 130.25 + 52.50 = 834.

**Frequency.** 2/2 fresh opens of each workbook. In [the control](cases/vshop16.xlsx), the stock limit in the same rule uses `VLOOKUP(D2,Stock!$A$2:$B$5,2,FALSE)` in place of `XLOOKUP(D2,Stock!$A$2:$A$5,Stock!$B$2:$B$5)`. The App refused 11, then [accepted six and calculated 834](cases/good6v16.png).

## The same refusal with INDEX and XMATCH in a school fee check

**Medium · enrolment blocked.** On `b0bf095da98eb7e12151ec911259a33ff1259d26` a second kind of lookup disagrees with the worksheet. This check has no default for a failed lookup.

1. In a fresh session open [checktuition39.xlsx](cases/checktuition39.xlsx). Select O3 on Intake. Compare the three fees in E2:E4 with the price list in I2:J4 and the independent calculations in O2:O4.
2. Choose Data → Data Validation → Circle Invalid Data. The Stop rule starting at E2 is `=E2=INDEX(J$2:J$4,XMATCH(B2,I$2:I$4,0))`.
3. Switch to App → Enrol. Enter G04, AB, Bus, Autumn, 6800 and 450 in order. Submit once. Save As and check whether the table gained a row.

**Observed in 2/2 fresh opens.** The grid [circles all three fees](cases/ratesfee39b.png), including 6,800 for AB. The form [refuses 6,800](cases/fee39b.png) and both downloads have three bills totalling 22,250.

**Expected.** AB is the second entry and O3 correctly returns 6,800. No fees should be circled. This application adds 6,800 tuition and 450 transport, bringing the total to 29,500.

**Control.** In [match39.xlsx](cases/match39.xlsx) the rule uses MATCH with literal question marks and asterisks escaped. The same steps [accepted the full bill](cases/fee39c.png). Changing the rule while the rejected draft was still in the form also let that draft through. Undo removed the bill and Redo restored it. [The saved copy](cases/matchfee39.xlsx) reopened with all four bills and 29,500.
