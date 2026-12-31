# The saved chart hides which rental plan runs out of cash

**Medium · confusing comparison.** A landlord comparing a quick repair with a full refit can see a 651.32 shortfall in month two. Neither the saved chart nor its source table identifies the plan that needs the money. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [options21.xlsx](cases/options21.xlsx) and choose Model map. Both plans start with 5,000. The [two Cash blocks](cases/routes21a.png) identify their sources as Quick!B2 and Full!B2.
2. Click Scope. Click the dot on the right of Quick!B2, then the one on Full!B2. Click Log and press Step six times, once per month.
3. Click **Keep on a worksheet**, switch to Grid and choose Recording. Check the headings in B1 and C1 and both entries in the chart legend. Choose File → Save As. Reopen [the saved comparison](cases/twoplans21a.xlsx) in a fresh session and check Recording again.
4. Repeat from the original, choosing Full!B2 first this time. Compare [the second download](cases/twoplans21b.xlsx) with the first.

**Observed.** The [scope log](cases/trace21a.png), both column headings and both legend entries say only `B2`. With Quick first, [the orange series goes below zero](cases/againplans21a.png). With Full first, [the blue series goes below zero](cases/againplans21b.png). A reader cannot rely on sheet order to identify the series. On reopening, both original Cash cells are back at 5,000 at tick zero.

**Expected.** The recording needs to distinguish Quick!B2 from Full!B2 just as the map does. The numbers are correct. At month two Quick has 5,000 + 3,100 − 2 × 2,550 = 3,000. Full has two vacant months and 5,000 − 2 × 2,825.66 = −651.32.

**Frequency.** 2/2 fresh starts through saving and reopening, one in each order.

**Control.** In a fresh copy, before opening Model map, I selected B2 on Quick and typed `QuickCash` in the cell address box, then did the same with `FullCash` on Full. After the same six steps and a fresh reopen, the [chart legend identified both series](cases/knowncash21.png). The numbers were unchanged.
