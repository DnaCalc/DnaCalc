using System;
using DnaCalc;
using Excel=Microsoft.Office.Interop.Excel;
using var engine = new DnaCalcEngine();
double[] codes = {101,102};
double[,] column = {{101},{102}};
double[,] prices = {{150,75},{400,200}};
engine.Define("FLAT_CODES", (double n)=>codes);
engine.Define("COL_CODES", (double n)=>column);
engine.Define("OBJ_CODES", (double n)=>new object[]{101,102});
var book = engine.NewWorkbook();
book["A1:C1"] = new object[,] { { "Code", "Regular", "Trade" } };
book["A2:A3"]=codes;
book["B2:C3"]=prices;
int i = 5;
foreach (string fn in new[]{"FLAT_CODES(1)","COL_CODES(1)","OBJ_CODES(1)","A2:A3","SEQUENCE(2,1,101)"}) {
  book[$"A{i}"]="="+fn;
  book[$"C{i}"]="=ROWS("+fn+")";
  book[$"D{i}"]="=COLUMNS("+fn+")";
  book[$"E{i}"]="=XLOOKUP(102,"+fn+",B2:C3)";
  book[$"G{i}"]=$"=XLOOKUP(102,A{i}#,B2:C3)";
  Console.WriteLine($"{fn} direct: {engine.Formula("=ROWS("+fn+")").Value} x {engine.Formula("=COLUMNS("+fn+")").Value}");
  i+=3;
}
void Inspect(DnaCalcWorkbook b) {
  b.Calculate(true);
  for (int row=5;row<=17;row+=3){
    Console.WriteLine($"{b.Formula("A"+row)}");
    for(int j=row;j<row+2;j++){
      foreach (var v in (object[,])b[$"A{j}:H{j}"]) Console.Write($"{v}\t");
      Console.WriteLine();
    }
  }
}
Inspect(book);
book.Save("vectors.xlsx");
Inspect(engine.OpenWorkbook("vectors.xlsx"));
var app = book.Application();
foreach (object x in new object[]{codes,column,new object[]{101,102},app.Range["A2:A3"],app.Range["A2:A3"].Value2}) {
    try {
        var p = app.WorksheetFunction.XLookup(102,x,prices);
        if (p is object[,] a)
            Console.WriteLine($"{x.GetType()}: {a.GetLength(0)} x {a.GetLength(1)}, first {a[a.GetLowerBound(0),a.GetLowerBound(1)]}");
        else Console.WriteLine($"{x.GetType()}: {p}");
    }
    catch(Exception e) { Console.WriteLine(e.Message); }
}
