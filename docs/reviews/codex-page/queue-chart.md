# The queue chart plots tick numbers as queue sizes

**High · wrong saved chart.** A two-step run moves seven jobs per step from Waiting to Done. The total stays at 25. The exported chart loses that constant series and shows four positions even though there are only three readings. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [flow0.xlsx](cases/flow0.xlsx). On Sheet1 click B4. Switch to Model map. The paused model has 25 jobs waiting, none done and a rate of 7.
2. Select Waiting and click On the scope. Repeat for Done and Total in that order. Open Log.
3. Press Step twice, waiting for each tick. Check [the log](cases/flowlogb.png). Choose Keep on a worksheet.
4. Switch to Grid and open Recording. Compare the table and chart. Save As, open the download in a fresh session and check Recording again.

**Observed.** [The saved sheet](cases/flowendb.png) has the right numbers. Its chart uses a different series for each row. The first goes through 0, 25, 0, 25 at positions 1–4. That combines a tick number, Waiting, Done and Total. The legend says Series1, Series2 and Series3. In [the workbook](cases/movedb.xlsx), `xl/charts/dnaChart.xml` uses A1:D1 as the X values and rows A2:D2, A3:D3 and A4:D4 as the Y values.

**Expected.** Keep on a worksheet promises a chart of the scope recording. The Model map guide (`docs/design/front-end/book/07-model-map.md`, “Ports, scope and log”) describes each channel as a block's value. The horizontal axis should be ticks 0, 1, 2. Waiting should fall from 25 to 18 to 11, Done should rise from 0 to 7 to 14, and Total should stay at 25.

**Frequency.** 2/2 fresh starts through save and reopen. Undo and Redo of “Chart the recording” on the first run restored the same wrong chart. In separate runs with the same model and channel order, three steps still gave one series per tick. With [four steps](cases/flowchartd.png) the chart used the tick column and all three channel names correctly. Five steps also worked.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens through Keep and Save As. Both logs showed 25 throughout for Total, but the charts still used A2:D2, A3:D3 and A4:D4 as their three data series.
