# Moving a trip to Paid gives the clerk an unmarked total of 315 instead of 665

**Medium · misleading total in Manual calculation mode.** Board updates which trips are paid and adds an old fare to the new total. A clerk reconciling the shuttle cash can be 350 short on paper. The saved file has the correct amounts. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [shuttle24.xlsx](cases/shuttle24.xlsx) in a fresh session. The rate is 35 per rider in G1. Evening is already Paid for four riders, or 140. Morning and Late are Due.
2. In Grid select Formulas → Calculation Options → Manual. Leave Format Stale Values on. Switch to Board. Lanes shows Status and Total shows Fare.
3. Double-click Morning. Change Riders from 5 to `15`, press Tab and close the Row panel. Click Morning and press Ctrl+Right once to move it to Paid.
4. Read the [Paid total and both cards](cases/oldbus24e.png). From the view menu choose Side by side with → Grid. Compare Morning’s fare and the Paid total in the two views, then press F9.
5. To check the file, repeat steps 1–3 from a fresh start. Switch to Grid, select D2 and choose File → Save As before pressing F9. Open [the download](cases/fare24b.xlsx) in a fresh session and switch to Board.

**Observed.** [Board shows Paid 315](cases/sidefare24d.png), including 175 for Morning beside the new 15 riders. Grid strikes through that 175 in D2 and the previous Paid total of 140 in G3. Board marks neither the fare nor the new total as out of date. The status bar does say Calculate. [F9 changes Paid to 665](cases/realfare24d.png) in both views. Save As also recalculates and [the copy opens at 665](cases/refare24b.png).

**Expected.** The previous Paid total was 140. The new one is (15 + 4) × 35 = 665. No calculation of the paid trips at either point gave 315. The guide explains the Calculate notice and F9 under “Where the buttons are” in `docs/user/README.md`. A newly computed lane total using that fare needs a visible indication that it includes an old amount, just as Grid marks the individual figures. The general Calculate notice does not say which totals are affected.

**Frequency.** 4/4 fresh starts showed 315. Two went through the side-by-side check and F9. Two went through Save As and fresh reopening. In a fresh [Automatic control](cases/sidefare24c.png) the same edits immediately gave 665. Two Undos restored the original rows and two Redos returned to 665.
