# ww4 chart value axes (Excel 16.0.20527, Windows, 2026-11-22)

Lane ww4 made 145 charts in Excel (column, line, area, bar, radar, scatter; data sets such as 90..100, 1..18,
10,12,9,11,14; chart heights 100 to 360 pt at 360 pt wide; label fonts 10, 12 and 16 pt) and read each value axis's
automatic `MinimumScale`, `MaximumScale` and `MajorUnit`. Compared with CalcHost's axis rule of then, 306 of the 435
readings matched; `chart-axis.json` (a WitnessSet) holds the other 129: per reading the data values (hex bits), chart
kind, height, width and font, Excel's answer (`expected_bits`) and the rule's (`calc_func`). The readings that matched
are not listed; for a chart with at least one listed reading, its unlisted readings equal the old rule's values.

Source: dna-koderbot `~/codex-runs/win-results/ww4/bank-rows/chart-axis.json` (ww4's report: "Chart axes measured
145 cases ... matched 306/435"). The full 145-case reading file stayed on Windows
(`C:\Work\DnaCalc\codex-runs\ww4\research\chart-axis.json`).

Used by calc-host `charts::dz2_dc_zjsg_13__automatic_value_axes_match_excels_ww4_readings` and
`calc_host::chart::AxisFit` (dc-zjsg.13). The one scatter reading (minimum 0 for values -3 to 10) fits no reading of
its data and is not used.
