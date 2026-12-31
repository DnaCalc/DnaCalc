using DnaCalc;
using (var engine = new DnaCalcEngine()) {
    var book = engine.NewWorkbook();
    book["A1:D1"] = new object[,] {{"Units","Value2","Formula","Formula2"}};
    book["A2:A4"] = new double[] {1,4,6};
    var excel = book.Application();
    excel.Range["B2:B4"].Value2 = "=$A2*75";
    excel.Range["C2:C4"].Formula = "=$A2*75";
    excel.Range["D2:D4"].Formula2 = "=$A2*75";
    foreach (char col in "BCD") book[$"{col}5"] = $"=SUM({col}2:{col}4)";
    Console.WriteLine($"{book["B5"]} {book["C5"]} {book["D5"]}");
    book.Save("cs-charges.xlsx");
}
using var again = new DnaCalcEngine();
var result = again.OpenWorkbook("cs-charges.xlsx");
result.Calculate(true);
Console.WriteLine($"{result["B5"]} {result["C5"]} {result["D5"]}");
