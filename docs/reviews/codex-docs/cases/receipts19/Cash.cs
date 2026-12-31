using DnaCalc;

object[] receipts = {"24 Dec 2026", 200, 125};
using (var e = new DnaCalcEngine()) {
    var b = e.OpenWorkbook("py-receipts.xlsx");
    for (int row = 2; row <= 4; row++) {
        int[] include = {1, row >= 3 ? 1 : 0, row >= 4 ? 1 : 0};
        var selected = e.FILTER(receipts, include);
        var direct = e.SUM(selected);
        var kept = e.SUM(selected is Array ? selected : new object[] {selected});
        var preview = e.Formula("=SUM(FILTER(A2:A4,B2:B4))");
        preview["A2:A4"] = receipts;
        preview["B2:B4"] = include;
        b["E"+row] = direct;
        b["G"+row] = kept;
        Console.WriteLine($"{selected} {direct} {preview.Value} {b["F"+row]} {kept}");
    }
    b.Save("cs-receipts.xlsx");
}
using var verify = new DnaCalcEngine();
var saved = verify.OpenWorkbook("cs-receipts.xlsx");
for (int i = 2; i <= 4; i++)
    Console.WriteLine($"{saved["E"+i]} {saved["F"+i]} {saved["G"+i]}");
