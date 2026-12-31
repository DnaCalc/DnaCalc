# What-if reports a profit range eight times in ten when half the bookings have no quote

**High · misleading forecast.** An organiser comparing venues sees every dot clear the profit target. Half the runs were too large to price. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [guest10.xlsx](cases/guest10.xlsx) in a fresh session. Use a window about 1,430 pixels wide. A venue quotes 55 a guest up to 100 guests. B2 is `=IF(B1>100,NA(),B1*55)`. B3 subtracts 2,750 in costs. The Uncertainty sheet gives Guests a low of 90, most likely 100 and high of 110.
2. From Sheet1 select B3 and switch to What-if. Choose **4 How sure?**. The saved Profit target is 1,000. Read the sentence, the Now row, and the dots on each side of the red target line.
3. In the picture click the farthest right dot for Guests, Most likely. Check Profit under You try, then click Drop.
4. As a control, return to Grid. Change B2 to `=IF(B1>100,0,B1*55)`, giving a definite loss of 2,750 above capacity. Return to What-if and compare. Undo once.

**Observed.** [The text](cases/runsb.png) puts Profit between 2,070.22 and 2,692.53 eight times in ten. It also says 150 of 300 runs gave no number and 50 of 100 reached the target. [All 50 Profit dots](cases/oddsb.png) are on the successful side of the line. Their labels run from 1,696.45 to 2,747.22. [The 120-guest dot](cases/turnawaya.png) confirms an unpriced booking gives #N/A. In the [control](cases/zerosb.png) the success rate stays at 50 of 100, now with 25 dots on each side. Undo restores the original discrepancy.

**Expected.** Eight in ten would require 240 of 300 runs in the stated interval. Only 150 have a numeric profit at all. A range calculated over just those 150 should say so. The picture should account for the unpriced outcomes or identify its dots as a sample of priced bookings only. The user guide in `docs/user/README.md`, under What-if, describes 300 runs and 50 dots representing possible futures. The page calls the futures equally likely.

**Frequency.** 2/2 fresh opens through the dot check, control and Undo. Redo on the second run returned to the 25/25 split. Also seen while creating the file.
