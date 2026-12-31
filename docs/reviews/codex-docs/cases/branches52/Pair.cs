using System;
using System.IO;
using DnaCalc;

foreach (var kind in new[]{"same","different"}) {
    var paths = new[]{Path.GetFullPath("North/Sales.xlsx"),
        Path.GetFullPath(kind == "same" ? "South/Sales.xlsx" : "South/Other.xlsx")};
    foreach (var opened in new[]{"NS","SN"}) foreach (var entered in new[]{"NS","SN"}) {
        using var engine = new DnaCalcEngine();
        var first = engine.OpenWorkbook(paths["NS".IndexOf(opened[0])]);
        var second = engine.OpenWorkbook(paths["NS".IndexOf(opened[1])]);
        var summary = engine.NewWorkbook();
        summary["A1:A3"] = new object[,] {{"North"},{"South"},{"Total"}};
        foreach (var k in entered) {
            int i = "NS".IndexOf(k);
            string path = paths[i];
            summary[$"B{i+1}"] = $"='{Path.GetDirectoryName(path)}/[{Path.GetFileName(path)}]Sheet1'!$B$1";
        }
        summary["B3"] = "=SUM(B1:B2)";
        summary.Calculate(true);
        var output = $"cs-{kind}-{opened}-{entered}.xlsx";
        Console.WriteLine($"{output} {summary["B1"]} {summary["B2"]} {summary["B3"]}");
        summary.Save(output);
    }
}
