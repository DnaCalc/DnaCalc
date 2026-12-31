# Reset on Bills discards the salary and overtime typed on Earnings

**High · lost entries.** Someone restoring the original costs in a household budget can lose changes made on a different page. Applying the remaining inputs leaves 7,850 available instead of 10,250. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [house13.xlsx](cases/house13.xlsx) in a fresh session. Switch from Grid to App. On Bills change Rent to `13800`, Tab and click Apply inputs. Left becomes 6,850.
2. On Earnings change Salary to `26750` and Overtime to `1500`, tabbing out of both. [Leave these pending](cases/draftearna.png).
3. On Bills change Food to `6340` and Tab. Switch to Earnings to verify that the two pending amounts are still there. Return to [Bills](cases/draftbilla.png).
4. Click **Reset** on Bills. Check [Rent 12,800 and Food 5,200](cases/resetbilla.png). Click **Apply inputs**. Check Earnings and Grid B1:B7. Save As and open [the download](cases/earn13b.xlsx) in a fresh session.
5. For comparison, repeat from the starting file through step 3. Instead of clicking Reset, enter `12800` and `5200` on Bills by hand, Tab and click Apply inputs.

**Observed.** There is no warning. [Earnings has reverted](cases/incomea.png) to 24,600 and 1,250. Apply leaves [the original 7,850](cases/balanceb.png), also present on reopening. Undo after Save As restored rent of 13,800 but neither earnings entry. Redo returned rent to 12,800.

**Expected.** The Pages section of `docs/design/front-end/MINI_APPS.md` limits Reset to the page showing and says Apply inputs covers the whole App. Reset should clear the food draft and restore the original rent while keeping the earnings draft. In the [manual comparison](cases/balancemanual.png), Apply on Bills correctly uses 26,750 + 1,500 − 12,800 − 5,200 = 10,250.

**Frequency.** 2/2 fresh opens through saving. Checked Undo and Redo in the first and reopened the second. Entering the bill amounts by hand worked on another fresh open.

Also 2/2 fresh opens in dark mode at 396 CSS pixels wide, once each with 125% and 150% display scaling emulated in Chrome. Tab through [the earnings changes](cases/dksmsalary.png), press Ctrl+Page Down and click Reset on [the untouched Bills page](cases/dksmbills.png). Ctrl+Page Up shows [both changes already lost](cases/dksmlost.png) before Apply.
