using System;
using DnaCalc;

using var excel = new DnaCalcEngine();
Console.WriteLine(excel.Call("STDEV.S", new[] { 2.0, 4, 4, 5 }));
double[] counts = { 2, 4, 4, 5 };
object[] imported = { 2.0, 4.0, 4.0, 5.0 };
object[] receipts = { 150.0, "300", 250.0 };
var book = excel.NewWorkbook();
book["A1:B1"] = new object[,] { { "Status", "Amount" } };
book["A2:A4"] = new[] { "Paid", "Pending", "Paid" };
book["B2:B4"] = receipts;
book["A5"] = "Paid total";
book["B5"] = "=SUMIF(A2:A4,\"Paid\",B2:B4)";
book["D1:G1"] = new object[,] { { "Function", "Call", "As object", "Sheet" } };
foreach (var (name,row) in new[] { ("SUM",2), ("COUNT",3), ("STDEV.S",4) }) {
    book[$"D{row}"] = name;
    book[$"E{row}"] = excel.Call(name, receipts);
    book[$"F{row}"] = excel.Call(name, (object)receipts);
    book[$"G{row}"] = $"={name}(B2:B4)";
}
Console.WriteLine($"SUM method {excel.SUM(receipts)}");
book["D5"] = "SUMPRODUCT";
book["A8:A11"] = imported;
book["E5"] = excel.Call("SUMPRODUCT", imported);
book["F5"] = excel.Call("SUMPRODUCT", (object)imported);
book["G5"] = "=SUMPRODUCT(A8:A11)";
Console.WriteLine($"double[] {excel.Call("SUMPRODUCT", counts)}");
book.Save("receipts.xlsx");
using var check = new DnaCalcEngine();
var saved = check.OpenWorkbook("receipts.xlsx");
Console.WriteLine($"Paid total {saved["B5"]}");
for (int i = 2; i <= 5; i++)
    Console.WriteLine($"{saved[$"D{i}"]} {saved[$"E{i}"]} {saved[$"F{i}"]} {saved[$"G{i}"]}");
