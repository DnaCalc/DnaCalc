using System;
using DnaCalc;

using var engine = new DnaCalcEngine();
double[] codes = { 101, 102 };
double[,] column = { { 101 }, { 102 } };
double[,] prices = { { 150, 75 }, { 400, 200 } };
Console.WriteLine($"Flat codes: {engine.ROWS(codes)} row(s), {engine.COLUMNS(codes)} column(s)");
Console.WriteLine($"Column: {engine.ROWS(column)} row(s), {engine.COLUMNS(column)} column(s)");

var book = engine.NewWorkbook();
book["A1:C1"] = new object[,] { { "Code", "Regular", "Trade" } };
book["A2:A3"] = codes;
book["B2:C3"] = prices;
book["A5:D5"] = new object[,] { { "Code", "Flat codes", "Column", "Sheet" } };
int row = 6;
foreach (double code in codes)
{
    var flat = (object[,])engine.XLOOKUP(code, codes, prices);
    var explicitColumn = (object[,])engine.XLOOKUP(code, column, prices);
    Console.WriteLine($"{code}  flat {flat.GetLength(0)}x{flat.GetLength(1)}: {flat[0,0]}, {flat[flat.GetLength(0)-1,flat.GetLength(1)-1]}");
    Console.WriteLine($"{code}  column {explicitColumn.GetLength(0)}x{explicitColumn.GetLength(1)}: {explicitColumn[0,0]}, {explicitColumn[0,1]}");
    book[$"A{row}"] = code;
    book[$"B{row}"] = flat[0,0];
    book[$"C{row}"] = explicitColumn[0,0];
    book[$"D{row}"] = $"=INDEX(XLOOKUP(A{row},A2:A3,B2:C3),1,1)";
    row++;
}
book["A8"] = "Total";
foreach (var c in "BCD") book[$"{c}8"] = $"=SUM({c}6:{c}7)";
book.Calculate(true);
Console.WriteLine($"Totals {book["B8"]}, {book["C8"]}, {book["D8"]}");
book.Save("prices.xlsx");
