using System;
using DnaCalc;
using var engine = new DnaCalcEngine();
var book = engine.NewWorkbook();
book["E1"] = "=1/0";
Console.WriteLine(book["E1"] is ExcelError.ExcelErrorDiv0);
Console.WriteLine(typeof(ExcelEmpty) == typeof(DnaCalcEmpty));
Console.WriteLine(typeof(ExcelMissing) == typeof(DnaCalcMissing));
