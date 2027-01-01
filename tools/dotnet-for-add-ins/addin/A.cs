using System; using System.IO; using ExcelDna.Integration;
public class AddIn : IExcelAddIn {
  public void AutoOpen() { File.WriteAllText(Path.ChangeExtension(ExcelDnaUtil.XllPath, ".txt"), typeof(object).Assembly.Location + "\nDOTNET_ROOT=" + Environment.GetEnvironmentVariable("DOTNET_ROOT")); }
  public void AutoClose() { }
  [ExcelFunction] public static string InWizard(double x) => ExcelDnaUtil.IsInFunctionWizard() ? "wizard" : "sheet " + x;
  [ExcelFunction] public static string WhichNet() => typeof(object).Assembly.Location;
}
