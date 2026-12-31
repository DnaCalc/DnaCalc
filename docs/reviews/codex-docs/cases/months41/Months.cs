using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var route in new[] { "close", "keep", "direct", "retry" })
{
    using var engine = new DnaCalcEngine();
    var jan = engine.OpenWorkbook("Jan.xlsx");
    var feb = engine.OpenWorkbook("Feb.xlsx");
    var app = jan.Application();
    var target = app.Workbooks["Feb.xlsx"];
    Excel.Worksheet sheet = (Excel.Worksheet)target.Worksheets[1];
    var paid = sheet.Range["B2"];
    Console.WriteLine($"{route} {target.Name} {sheet.Range["A1"].Value2} {paid.Value2}");
    if (route == "direct") paid = feb.Application().Range["B2"];
    if (route != "keep") jan.Close();
    try
    {
        paid.Value2 = 350;
        Console.WriteLine("updated");
    }
    catch (Exception error)
    {
        Console.WriteLine(error.GetType().Name + " " + error.Message);
        if (route == "retry") feb.Application().Range["B2"].Value2 = 350;
    }
    Console.WriteLine($"February open {feb["A1"]} paid {feb["B2"]} due {feb["B3"]}");
    feb.Save($"cs-{route}.xlsx");
}
