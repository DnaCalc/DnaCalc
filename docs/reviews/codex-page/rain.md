# Changing the daily rate erases a saved 12-day forecast and turns a 300 loss into a 600 profit

**High · lost scenario input and wrong forecast.** A hire desk keeps a Rain case for a slow month. After a new minimum for planned hire days, changing the price alone permanently removes the shorter month from the case. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [wet25.xlsx](cases/wet25.xlsx). Grid has 24 hire days at 90 and profit `=B1*B2-1200`. Rain was [saved at 12 days and 70](cases/rain25.png) in [this earlier copy](cases/rain25.xlsx) using What-if → You try → Keep. A whole-number Stop rule of 15 to 31 was then added to B1. The starting file still contains both Rain values.
2. Switch to What-if. In the **Rain** column change only Daily from 70 to 75 and press Enter. Choose File → Save As.
3. Open [the download](cases/price25b.xlsx) in a fresh session. Select B1 and choose Data → Data Validation → Data Validation… . Lower Minimum to 10 and click OK. Now both 12 and 24 are allowed.
4. Switch to What-if. Click Rain in the picture, choose **Enter in cells**, return to Grid and select B3.

**Observed.** Even before the price change, [Rain shows 24 days and 480 profit](cases/shown25b.png) without warning. [Editing Daily gives 600](cases/updated25a.png). The download has lost the 12. In `xl/worksheets/sheet1.xml` the Rain scenario goes from two inputs (B1 = 12 and B2 = 70) to one (B2 = 75). Lowering the minimum no longer brings the 12 back. [Grid shows 24 × 75 − 1,200 = 600](cases/signed25b.png) in [the applied workbook](cases/month25b.xlsx).

**Expected.** The What-if section of `docs/user/README.md` says Keep saves the trial as an Excel scenario. The new minimum can justify refusing to apply 12 days. It does not justify silently substituting the current plan or deleting a saved assumption when the user edits a different field. Warn about the conflict and preserve the days. With 12 allowed again, Rain should give 12 × 75 − 1,200 = **−300**.

**Frequency and controls.** 2/2 fresh opens through changing Daily, saving, reopening, lowering the minimum and applying Rain. Both downloads had the same single input. Saving without editing Daily and then lowering the minimum [restored 12 days and −360](cases/returncase25c.png). In another fresh open I lowered the minimum **before** changing Daily. [Both inputs remained](cases/goodrain25d.xlsx) and [Rain gave −300](cases/right25d.png). Enter in cells, Undo and Redo gave −300, 960 and −300.
