using System;
using DnaCalc;

using DnaCalcFunctions excel = new();
foreach (var rates in new[] { new[] { 0.08, 0.09, 0.10 }, new[] { 0.09, 0.10 }, new[] { 0.10 } })
{
    var monthly = Array.ConvertAll(rates, rate => rate / 12);
    var result = excel.PMT(monthly, 240, -250_000);
    Console.WriteLine($"{rates.Length} rates returned {result.GetType()}");
    try
    {
        var payments = (object[,])result;
        Console.WriteLine($"first payment: {payments[0, 0]:F2}");
    }
    catch (InvalidCastException error) { Console.WriteLine(error.Message); }
    Console.WriteLine($"over 2300: {excel.COUNTIF(result, ">2300")}");
    var rows = result as object[,] ?? new object[,] {{ result }};
    Console.WriteLine($"kept as a row: {rows[0,0]:F2} over 2300: {excel.COUNTIF(rows, ">2300")}");
}
