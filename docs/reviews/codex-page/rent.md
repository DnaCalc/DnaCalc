# What-if treats rent of 2000 as a year and misses an affordable budget

**High · wrong advice.** The default test varies rent by just 3, ranks supplies above rent and misses a solution within 5% of the current rent. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start with a blank Grid. Paste at A1, leaving the numbers in General format.

   ```text
   Rent	2000
   Supplies	150
   Monthly cost	=B1+B2
   ```

2. Select B3 and switch to What-if. Enter 2050 in Target for Monthly cost. In the picture, clear the low limit under Rent and press Enter to use the default.
3. Read What matters? and What does it take? Choose **Give each input a range**, then File → Save As. Check the Uncertainty worksheet in [the download](cases/rent2.xlsx).
4. As a control, repeat steps 1–2 and type 1800 and 2200 as the low and high for Rent. Click the suggested rent, then **Enter in cells** and check Grid.

**Observed.** [Supplies ranks first](cases/renta.png). The view says no single input reaches 2050 within its range. Supplies goes from 135 to 165 as expected. Rent goes from 1997 to 2003, just 0.15% either way. [Those limits are saved](cases/renttable2.png). The answer is consistent with the limits shown. The error is in choosing them.

**Expected.** The What-if section of `docs/user/README.md` promises a tenth either side by default. The low-limit tooltip also says “Leave it empty for a tenth less than now.” Rent of 2000 should give 1800–2200. A 10% change in rent moves the total by 200, compared with 15 for supplies. [Using those limits](cases/rentright.png) puts rent first and finds 1900. [Grid confirms](cases/rent2050.png) 1900 + 150 = 2050. Undo and Redo gave 2150 and 2050.

**Frequency.** 2/2 fresh budgets through Save As, with a fresh reopen of the second download. Also seen on Fixed cost of 2000. The three-unit spread matches the year rule in `apps/dna-view-whatif/src/model.rs`, function `usual_range`. The input here is an expense.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts through step 3's target check. Click Explore after selecting What-if. With the low limit cleared, the rent range was still 1997–2003 and the view ruled out 2050.
