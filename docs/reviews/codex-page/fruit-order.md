# Selling fruit erases the previous lunch when the cashier left Note empty

**High · lost sale and wrong saved takings.** The counter confirms both orders, but the kitchen loses a meal, a fruit and a juice. The saved register is short by 54.25. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [lunch30.xlsx](cases/lunch30.xlsx) in a fresh session. Switch to App. The Lunches table already has two orders totalling 89.25.
2. In Add to Lunches [tick Meal, Fruit and Juice](cases/allthree30a.png). Leave Note empty and click Submit. Wait for [confirmation of row 3](cases/lunchadded30b.png), three orders and 143.50 in takings.
3. For the next customer [tick only Fruit](cases/onlyfruit30b.png). Leave Note empty again. Click Submit once. Compare the confirmation, last order and totals with step 2.
4. Choose File → Save As. Open [the download](cases/fruit30b.xlsx) in a fresh session. In Grid select E4. Compare rows 4 and 5, then H1:H5 and the App.

**Observed.** Both submissions say “Added to Lunches as row 3.” [After the second sale](cases/fruitposted30b.png) there are still three orders. [The saved table](cases/refruit30b.png) ends at E4. Meal and Juice in row 4 have changed from TRUE to FALSE. The charge formula remains and gives 6.50 instead of 54.25. Row 5 is empty. Takings are 95.75, with two meals, two fruits and one juice.

**Expected.** The entry form section of `docs/design/front-end/MINI_APPS.md` says Submit adds a row at the bottom of the table. Three ticked boxes and a charge are a completed sale even without a note. Charge should be 35 + 6.50 + 12.75 = 54.25 in E4 and 6.50 in E5. Four orders give **150.00**, three meals, three fruits and two juices.

**Frequency and history.** 2/2 fresh opens through saving, fresh reopening and resaving. In the first run Undo after the fruit sale restored the full lunch and 143.50. Redo replaced it again.

**Control.** In a fresh open I typed `Regular` in Note for the full lunch only. With the same boxes and still no note on the fruit sale, Submit confirmed row 4. [The reopened register](cases/refruit30c.png) in [the control file](cases/fruit30c.xlsx) kept both orders and all 150.00.

**Already saved orders are affected too.** In 2/2 additional fresh opens of [the file saved after step 2](cases/three30.xlsx), I checked [the three ticks in Grid](cases/beforefruit30e.png) before switching to App. Submitting only Fruit once, then saving and reopening, again replaced the 54.25 already on file. The loss does not depend on submitting twice in one session.

**Recovery check.** After the overwrite in a further fresh session, I reloaded the browser before saving. Inspect diff listed “Add row to Lunches”. Restore replayed the overwrite. One [Undo brought the full lunch back](cases/undomeal30.png). I entered `Regular` in D4 and resubmitted the fruit sale with `Bag` in Note. [All four orders reopened correctly](cases/savedmeal30.png).

**Three identical orders.** In two further fresh opens of lunch30.xlsx I repeated step 2 three times, using Tab and Space for the boxes and Enter on Submit. I waited for each confirmation and the boxes to clear. Dark theme, once at 432 CSS pixels with 125% scaling and once at 360 with 150%, emulated in Chrome. [All three confirmations named row 3](cases/repeatmeal30f2.png). Both downloads [reopened with only one of the three lunches](cases/oneorder30g.png). Instead of five orders totalling 89.25 + 3 × 54.25 = 252.00, both showed three orders and 143.50.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** Two fresh opens of lunch30.xlsx again gave row 3 for both sales with Note empty. Both downloads reopened at 95.75 for three orders. In the first run Undo restored 143.50 and Redo returned 95.75. See [the second download](cases/fruit30r38b.xlsx) and [its reopened register](cases/refruit30r38b.png).
