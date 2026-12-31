using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var test in new[] { "missing", "waived", "received" })
{
    using var engine = new DnaCalcEngine();
    var b = engine.NewWorkbook();
    b["A1:E1"] = new object[,] { { "Day", "Original", "Value2", "Book", "Single" } };
    b["A2:A7"] = new[] { "Mon", "Tue", "Wed", "Days", "Mean", "Invoice" };
    b["B2"] = 180;
    if (test != "missing") b["B3"] = test == "waived" ? 0 : 150;
    b["B4"] = 240;

    Excel.Application app = b.Application();
    var days = app.Range["B2:B4"];
    var data = (object[,])days.Value2;
    var tuesday = data[data.GetLowerBound(0)+1, data.GetLowerBound(1)];
    Console.WriteLine($"{test} Tuesday = {tuesday ?? "null"}");
    var fn = app.WorksheetFunction;
    Console.WriteLine($"Average by range {fn.Average(days)}, by values {fn.Average(data)}, engine {engine.AVERAGE(data)}");
    app.Range["C2:C4"].Value2 = data;
    b["D2:D4"] = data;
    for (int i=2; i<=4; i++)
    {
        var value = app.Range["B"+i].Value2;
        try { app.Range["E"+i].Value2 = value; }
        catch (NullReferenceException) when (value is null)
        {
            Console.WriteLine($"E{i} null write threw NullReferenceException, using ClearContents");
            app.Range["E"+i].ClearContents();
        }
    }

    foreach (var c in "BCDE")
    {
        b[$"{c}5"] = $"=COUNT({c}2:{c}4)";
        b[$"{c}6"] = $"=AVERAGE({c}2:{c}4)";
        b[$"{c}7"] = $"=IF({c}5=3,SUM({c}2:{c}4),\"Hold\")";
    }
    b.Calculate(true);
    b.Save(test+".xlsx");
    using var verify = new DnaCalcEngine();
    var copy = verify.OpenWorkbook(test+".xlsx");
    copy.Calculate(true);
    for (int i=2; i<=7; i++)
        Console.WriteLine($"{copy["A"+i]} {copy["B"+i]} {copy["C"+i]} {copy["D"+i]} {copy["E"+i]}");
}
