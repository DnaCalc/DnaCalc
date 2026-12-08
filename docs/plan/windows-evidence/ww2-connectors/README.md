# ww2 connector detours (Excel 16.0, Windows, 2026-11-22)

Lane ww2's object run (step `connectors-detour`) left three pairs of 60x40 pt rectangles on sheet `Connectors`, each
pair joined by a curved connector, and saved `chart-print-twin.xlsx`. `result-connectors.json` holds that step's
readings: per connector, the COM begin and end connection sites and the end shape's Left/Top in points. `drawing2.xml`
is the saved file's drawing part as Excel wrote it: the shapes' anchors and xfrm, and each connector's
`stCxn`/`endCxn`, preset (`curvedConnector4`, `3`, `5`), turn, flips, xfrm and adjust values. The script itself stayed
on Windows.

Source: dna-koderbot `~/codex-runs/win-results/ww3/xl1/ww2-objects/chart-print-twin.xlsx`
(SHA-256 f85aa62e215cf669502369bb2379bbbeabf9792ef2a3a54def6f5868916216c9, listed in that folder's SHA256SUMS.txt).
The workbook is our own lane's output; nothing from a corpus file.

Used by calc-host `report_objects::dz2_dc_zjsg_5__curved_detours_match_excels_ww2_routes` (dc-zjsg.5).
