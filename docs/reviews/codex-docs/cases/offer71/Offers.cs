using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var route in new[] { "held", "index", "refresh" }) {
    var path = route + "-cs.xlsx";
    using (var engine = new DnaCalcEngine()) {
        var book = engine.OpenWorkbook("offers.xlsx");
        Excel.Application app = book.Application();
        var sheet = (Excel.Worksheet)app.ActiveSheet;
        dynamic old = sheet.Scenarios(route == "index" ? (object)2 : "Approved");
        dynamic draft = sheet.Scenarios("Draft");
        Console.WriteLine($"{route} {old.Name} {draft.Name}");
        old.Name = "Previous";
        draft.Name = "Approved";
        if (route == "refresh") old = sheet.Scenarios("Previous");
        old.Delete();
        book.Save(path);
    }
    using (var engine = new DnaCalcEngine()) {
        var book = engine.OpenWorkbook(path);
        Excel.Application app = book.Application();
        var sheet = (Excel.Worksheet)app.ActiveSheet;
        Console.WriteLine($"Count {sheet.Scenarios().Count}");
        dynamic left = sheet.Scenarios(1);
        left.Show();
        book.Calculate(true);
        Console.WriteLine($"Left {left.Name} {book["B3"]} {book["B4"]:F2}");
        book.Save(route + "-cs-shown.xlsx");
    }
}
