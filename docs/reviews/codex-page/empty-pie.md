# Linking the shop names leaves a sales pie empty in both Grid and Notebook

**Medium · unusable chart.** A report built from linked cells loses all four slices. The sales figures survive in the sheet. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Start with a blank Grid. Paste this at A1.

   ```text
   Shop	Sales
   East	40
   West	80
   North	10
   South	60
   ```

2. At D1 paste the linked report below. Check that the two lists look identical.

   ```text
   Shop	Sales
   =A2	=B2
   =A3	=B3
   =A4	=B4
   =A5	=B5
   ```

3. Select D1:E5. Choose Insert → Insert Pie or Doughnut Chart → Pie. Click D2 and check the chart. Undo and Redo the insertion.
4. File → Save As. Open [the download](cases/shops13b.xlsx) in a fresh session. Switch to Notebook, choose Chart, enter `Sheet1!"Chart 1"` in Workbook chart and click Add chart.
5. For comparison, repeat from blank with East, West, North and South typed directly in D2:D5. Keep the formulas in E.

**Observed.** [The new chart](cases/pie13a.png) has a Shop title, keys 1 to 4 and no pie. The [reopened Grid](cases/openpie13b.png) and [Notebook](cases/npie13a.png) both show it empty. The file puts Shop first as a series of values from D2:D5, followed by Sales. It has no category reference. The same range used for a [clustered column chart](cases/teamsa.png) gives a Shop series in the legend and numbers in place of shop names.

**Expected.** D2:D5 contain four text results and E2:E5 contain the only numbers. The pie should show the four shops' shares of 190, with West largest at 80 and North smallest at 10. Using the identical names directly gives [that pie in Grid](cases/openpie13d.png) and [in Notebook](cases/npie13d.png). That download uses D2:D5 as category labels and Sales as its only series.

**Frequency.** 2/2 independent blank workbooks through Undo, Redo, save, fresh reopen and Notebook. The direct-name comparison passed through the same steps.
