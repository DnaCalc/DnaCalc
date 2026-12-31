# Choosing a forecast with 3,105.77 left puts a 1,440.24 loss in the hire budget

**High · wrong forecast applied and saved.** After exploring a daily hire quote, choosing another dot takes only the fuel cost from that forecast. The new trial and the saved budget combine costs from different runs. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [hire28.xlsx](cases/hire28.xlsx) in a window about 1,440 pixels wide. On Sheet1, Reserve is `=15000-30*B1-B2`. At 450 a day and 1,000 for fuel, 500 remains. Both costs have ranges on Uncertainty.
2. Select B3 and switch to What-if. Under **You try** enter `520` for Daily and press Enter. Click **4 How sure?**. [All 50 dots are below zero](cases/beforefuel28a.png).
3. Click the top dot of the rightmost orange stack (−1,415.476886). Wait for [a new set of dots](cases/firstfuel28a.png). The caption now says the picture uses worksheet values. The rightmost dot is on its own, well above the zero target.
4. Hover over that far-right green dot. Its title offers 3105.774513. Click it. Compare Reserve and the two inputs with the selected dot. Click **Enter in cells**.
5. Switch to Grid. Select B3. Undo, Redo, File → Save As. Open [the download](cases/appliedfuel28b.xlsx) in a fresh session and check B1:B3.

**Observed.** The first dot gives the stated loss at 520 a day and 815.476886 for fuel. The second dot [stays outlined on the profitable side while Reserve shows −1,440.244453](cases/lastfuel28b.png). Fuel changes to 840.244453 but Daily stays at 520. Enter in cells applies this combination. Undo restores 500, Redo restores the loss and [the download reopens with the loss](cases/savedfuel28b.png).

**Expected.** The What-if guide in `docs/user/README.md` says pressing a dot shows which inputs produced that future. If Daily stays fixed at 520, the 30 days alone exceed the budget by 600 and no positive dot is possible here. If the picture offers worksheet futures, selecting the 3,105.77 dot should bring in its daily rate too. The displayed reserve should agree with the selected dot before the user chooses Enter in cells.

**Frequency and control.** 2/2 fresh starts through Undo, Redo, saving, reopening and resaving. In a third fresh session I went directly to How sure? without entering 520 and selected [the same 3,105.774513 dot](cases/lastfuel28c.png). It supplied 368.4660345 per day and 840.244453 for fuel. [This budget](cases/appliedfuel28c.xlsx) reopened with 3,105.77 left.

**Arithmetic check.** I used `DNACALC.UNCERTAIN` for [300 pairs of costs](cases/runs28.xlsx) and separately recomputed both balances for each pair. Run 122, worksheet row 123, has the selected fuel cost. Column D gives 15,000 − 30 × 368.4660345 − 840.244453 = 3,105.77 rounded. Column E uses 520 and gives −1,440.24. There were 203 nonnegative balances at the sampled rates and none at 520.
