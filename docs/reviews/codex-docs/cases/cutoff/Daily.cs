using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string mode in new[] { "late", "full", "first" }) {
    string name = $"cs-{mode}.xlsx";
    using (var e = new DnaCalcEngine()) {
        var b = e.NewWorkbook();
        Excel.Application app = b.Application();
        if (mode == "first") app.ActiveWorkbook.Date1904 = true;
        b["A1:E1"] = new object[,] { { "Amount", "Due", "Cutoff", "Due before", "Cutoff year" } };
        app.Range["A1:E2"].ColumnWidth = 17;
        app.Range["B2:C2"].NumberFormat = "yyyy-mm-dd";
        b["A2"] = 1200;
        b["C2"] = "=DATE(2027,1,1)";
        b["D2"] = "=IF(B2<C2,A2,0)";
        b["E2"] = "=YEAR(C2)";
        Console.WriteLine($"{mode} {app.Calculation} {b["C2"]}");
        if (mode != "first") app.ActiveWorkbook.Date1904 = true;
        b.Enter("B2", "1 Feb 2027");
        b.Calculate(mode == "full");
        Console.WriteLine($"{b["B2"]} {b["C2"]} {b["D2"]} {b["E2"]} {app.Range["C2"].Text}");
        b.Save(name);
    }
    using var check = new DnaCalcEngine();
    var read = check.OpenWorkbook(name);
    Console.WriteLine($"Reopened {read["B2"]} {read["C2"]} {read["D2"]} {read["E2"]}");
}
