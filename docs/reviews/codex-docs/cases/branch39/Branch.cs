using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var route in new[] { "application", "range", "book", "reverse" })
{
    using var first = new DnaCalcEngine();
    using var second = new DnaCalcEngine();
    var north = first.NewWorkbook();
    var south = second.NewWorkbook();
    north["A1:B2"] = new object[,] { { "North", 1200 }, { "Paid", 150 } };
    south["A1:B2"] = new object[,] { { "South", 750 }, { "Paid", 200 } };
    foreach (var book in new[] { north, south })
    {
        book["A3"] = "Due";
        book["B3"] = "=B1-B2";
    }

    var target = route == "reverse" ? south : north;
    var other = route == "reverse" ? north : south;
    Excel.Application app = target.Application();
    Console.Write($"{route}  {app.Range["A1"].Value2}");
    Excel.Range payment = app.Range["B2"];
    Excel.Application check = other.Application();
    Console.Write($"  checked {check.Range["A1"].Value2}");
    Console.Write($"  same app now says {app.Range["A1"].Value2}");
    if (route == "range") payment.Value2 = 350;
    else if (route == "book") target["B2"] = 350;
    else app.Range["B2"].Value2 = 350;
    Console.WriteLine($"  North {north["B2"]} due {north["B3"]}  South {south["B2"]} due {south["B3"]}");
    north.Save($"{route}-North.xlsx");
    south.Save($"{route}-South.xlsx");
}
