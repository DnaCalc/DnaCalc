# What-if recommends the current 12% rate for a target that needs 12.49%

**High · wrong advice.** A reader copying the stated rate misses the target by 490 on 100,000. The internal calculation is correct. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a blank workbook paste these two rows at A1. Leave the automatically assigned percentage format as it is.

   ```tsv
   Rate	12%
   Interest	=100000*B1
   ```
2. Select B2 and change Grid to What-if. Under Interest enter `12490` in Target and press Enter. Read “What does it take?”.
3. Click the red 12% recommendation, then Enter in cells. Switch to Grid and select B1. Compare the formula bar with the recommendation.
4. Save As, reopen the download, return to What-if and type the recommended `12%` into Rate under You try.

**Observed.** [The answer](cases/target.png) says “For Interest to be 12490: Rate 12%.” The same screen shows 12% currently gives 12000. It also calls the limits 11% and 13% while quoting results of 10800 and 13200. The button actually puts [12.49% into B1](cases/rate.png). After reopen, [typing the recommendation](cases/trial.png) takes 12490 back to 12000. The two rates look identical.

**Expected.** The answer and action should agree. 12490 ÷ 100000 = 0.1249, so the reader needs 12.49%. The endpoints are 10.8% and 13.2%. The worksheet can display whole percentages, but the What-if guide (`docs/design/front-end/WHAT_IF.md`, “What does it take?”) describes the answer as the value that alone reaches the target.

**Frequency.** 2/2 fresh books through step 3. Reopened one and checked step 4. Also saw the same ambiguity in a 24-payment loan, where 12% and 12.49% led to 5,648.82 and 5,676.31.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh workbooks. Click Explore after switching to What-if. For a target of 12490 both the recommendation and the red number still said 12%.
