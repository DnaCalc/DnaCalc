using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach(var worker in new[]{false,true}) {
 using var first = new DnaCalcEngine();
 var north=first.NewWorkbook();
 north["A1"]="North";
 north["B2"]=150;
 Excel.Application a=north.Application();
 var r=a.Range["B2"];
 Console.WriteLine(a.Range["A1"].Value2);
 void Lookup() {
  using var e=new DnaCalcEngine();
  var other=e.NewWorkbook();
  other["A1"]="South";
  other["B2"]=200;
  var app = other.Application();
  Console.WriteLine(app.Range["A1"].Value2);
 }
 if(worker){var t=new Thread(Lookup);t.Start();t.Join();}
 else Lookup();
 try { Console.WriteLine(a.Range["A1"].Value2); a.Range["B2"].Value2=350; }
 catch(Exception ex){Console.WriteLine(ex.GetType().Name+" "+ex.Message);}
 Console.WriteLine($"{worker}: {north["B2"]} {r.Value2}");
 Console.WriteLine(north.Application().Range["A1"].Value2);
}
