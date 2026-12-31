using DnaCalc;

foreach (var method in new[] { "set", "enter", "amount" }) {
    string path = "cs-" + method + ".xlsx";
    using (var engine = new DnaCalcEngine()) {
        var book = engine.OpenWorkbook("loan.xlsx");
        try {
            if (method == "set") book["B4"] = 275000;
            else book.Enter(method == "amount" ? "B1" : "B4", "275000");
        } catch (DnaCalcException error) {
            Console.WriteLine(error.Message);
        }
        book.Save(path);
    }
    using var verify = new DnaCalcEngine();
    var saved = verify.OpenWorkbook(path);
    saved.Calculate(true);
    Console.WriteLine($"{method}   {saved["B1"]}   {saved["B4"]}   {saved["B5"]}");
}
