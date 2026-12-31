# Applying a forecast erases the freight formula and a cheaper port no longer saves money

**High · lost formula and wrong saved balance.** A 200 reduction in charges leaves the workshop apparently over budget by 59.55 when it has 240 to spare. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [freight19p.xlsx](cases/freight19p.xlsx) in a fresh session with a wide window. On Budget select B1. It [sums three charges](cases/freight19p.png) of 200, 285 and 75. B2 subtracts that 560 from 600. The Uncertainty sheet still has a range for the original lump sum estimate, created with **Give each input a range** before replacing the estimate with `=SUM(B4:B6)`.
2. Select Budget!B2 and switch to What-if. Click the leftmost dot under Balance in **How sure?**. In [You try](cases/visit19a.png) check the change to B1 and click **Enter in cells**.
3. Return to Grid and select Budget!B1. Undo once, Redo once and choose File → Save As.
4. Open [the download](cases/total19b.xlsx) in a fresh session. Inspect [B1](cases/total19b.png). Change the port charge in B5 to 85. Check B1 and B2 again.

**Observed.** What-if offers the total itself as a fourth input alongside its three charges. The trial identifies B1 but gives no indication that applying it will destroy a formula. B1 becomes the constant 659.54581752352. [Undo restores the sum](cases/hist191a.png), Redo loses it again. After reopening, [reducing Port leaves both figures unchanged](cases/cheap19a.png). [Saved after the price cut](cases/cheap19a.xlsx).

**Expected.** The What-if section of `docs/user/README.md` describes inputs as numbers that formulas read. B1 is now a calculation. A range left over from when it was a number should not silently turn it back into one. If the user needs to replace a formula to apply a trial, warn before doing so. With the new charges, 200 + 85 + 75 = 360 and 600 − 360 = 240.

**Frequency.** 2/2 fresh opens through Undo, Redo, saving and reopening. Both downloads ignored a later change to 85 and, in separate opens, to 385. In a control I removed Freight with × under How sure? and tried Port at 385. What-if offered only three inputs. Enter in cells [preserved the sum and gave 660 freight and −60 remaining](cases/ctrlg19.png). No pending trial, saved scenario, row deletion or second workbook was needed for the loss.
