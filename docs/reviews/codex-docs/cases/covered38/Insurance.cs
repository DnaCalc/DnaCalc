using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

int visits = 0;
void Register(DnaCalcEngine engine)
{
    engine.Define("WITH_FEE", (double payment, double? fee = null) =>
    {
        visits++;
        return fee.HasValue ? (object)(payment + fee.Value) : "Review";
    });
    engine.Define("ADD_FEE", (double payment, double fee) => payment + fee);
}

void Check(DnaCalcWorkbook book, string name)
{
    visits = 0;
    book.Calculate(true);
    Console.WriteLine(name);
    for (int i = 7; i <= 10; i++)
        Console.WriteLine($"{book["A"+i]} | {book["B"+i]} | {book["C"+i]} | {book["D"+i]} | {book["E"+i]}");
    Console.WriteLine($"Calls to WITH_FEE: {visits}");
    book.Save(name);
}

using (var engine = new DnaCalcEngine())
{
    Register(engine);
    var book = engine.NewWorkbook();
    book["A1:B3"] = new object[,] { { "Amount", 250_000 }, { "Months", 240 }, { "Rate", 0.0925 } };
    book["A4"] = "Payment";
    book["B4"] = "=PMT(B3/12, B2, -B1)";
    book["A6:E6"] = new object[,] { { "Insurance", "Nullable", "Double", "Checked", "Worksheet" } };
    book["A8"] = 0;
    book["A9"] = 75;
    book["A10"] = "Omitted";
    for (int i = 7; i <= 9; i++)
    {
        book["B"+i] = $"=WITH_FEE(B$4,A{i})";
        book["C"+i] = $"=ADD_FEE(B$4,A{i})";
        book["D"+i] = $"=IF(ISBLANK(A{i}),\"Review\",ADD_FEE(B$4,A{i}))";
        book["E"+i] = $"=IF(ISBLANK(A{i}),\"Review\",B$4+A{i})";
    }
    book["B10"] = "=WITH_FEE(B$4)";
    var app = book.Application();
    app.Range["A1:E10"].ColumnWidth = 14;
    app.Range["B7:E10"].NumberFormat = "#,##0.00";
    Check(book, "pending.xlsx");
    book["A7"] = 125;
    Check(book, "approved.xlsx");
}
using (var engine = new DnaCalcEngine())
{
    Register(engine);
    Check(engine.OpenWorkbook("approved.xlsx"), "reopened.xlsx");
}
