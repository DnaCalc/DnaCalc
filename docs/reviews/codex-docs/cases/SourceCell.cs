using System;
using DnaCalc;
using DnaCalcEngine engine = new(seed: 3);
DnaCalcFormula f = engine.Formula("=IF(RAND()<0.5,A1,A2)");
f["A1:A2"] = new double[] { 100, 200 };
Console.WriteLine($"{f.Value} {string.Join(" and ", f.Reads)}");
Console.WriteLine($"{f.Value} {string.Join(" and ", f.Reads)}");
