# A falling backlog becomes a rising one when Notebook opens a replacement chart

**High · misleading saved report.** After a chart is deleted, a different chart takes its place under the old explanation on reopening. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. From a fresh session open [backlog.xlsx](cases/backlog.xlsx). In Notebook check the [original report](cases/old.png). The heading identifies A1:B4, outstanding cases. There are 60 on Monday, 45 on Tuesday and 30 on Wednesday.
2. Switch to Grid. Click the chart near its top edge and press Delete. Switch to Notebook to see the missing chart.
3. Back in Grid, select D1:E4, a separate series of cases. Insert → Insert Column or Bar Chart → Clustered Column. Leave the default name, Chart 1. Click E2. [Both lists and the new chart](cases/replacement.png).
4. Go to Notebook. Leave the broken entry as it is. File → Save As.
5. Open [the download](cases/replaced.xlsx) in a fresh session and switch to Notebook again.

**Observed.** At step 4 Notebook [warns of a deleted entry](cases/replaced.png) with `#REF!`. On reopening, [the warning is gone](cases/different.png). The same heading now sits above 15, 30 and 45. The apparent trend reverses. The outstanding cases in A:B never changed. Both files name the object Chart 1 in `customXml/item1.xml`. The chart's values refer to B2:B4 in the first and E2:E4 in the second.

**Expected.** A recipient should see the same missing-chart warning the author saw on saving. The author never selected the new chart for the Notebook. Reuse of the default name alone gives no assurance that the replacement illustrates the same data.

**Frequency.** 2/2 fresh starts from the attached book, each followed by a fresh reopen. Also seen when replacing a deleted marks chart with an absences chart. In that test Undo of the deletion brought back the original chart and Redo restored the missing-source warning.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens of backlog.xlsx. Each time, Notebook still showed #REF! at save and displayed the replacement's rising 15, 30 and 45 on reopening under the original heading.
