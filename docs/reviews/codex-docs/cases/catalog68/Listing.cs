using DnaCalc;
foreach (var mode in new[] { "product", "price", "both", "values" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("order.xlsx");
    switch (mode) {
    case "price":
        book["B4"] = "=E8+5";
        book["A4"] = "Tea";
        break;
    case "product":
        book["A4"] = "Tea";
        book["B4"] = "=E8+5";
        break;
    case "both":
        book.Enter("A4", "Tea");
        book.Enter("B4", "=E8+5");
        break;
    case "values":
        book["A4:B4"] = new object[,] { { "Tea", 65 } };
        break;
    }
    Console.WriteLine($"{mode} {book["A4"]} {book["B4"]} {book["E5"]} {book["E6"]} {book["E7"]}");
    book.Save("cs-" + mode + ".xlsx");
}
