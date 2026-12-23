// The Excel-DNA add-in in page_dotnet.zip, for the browser case `dotnet-add-in`.
using System;
using System.Linq;
using System.Threading.Tasks;
using ExcelDna.Integration;

public static class Functions
{
    [ExcelFunction(Description = "Adds two numbers")]
    public static double DotnetAdd(double a, double b) => a + b;

    [ExcelFunction]
    public static string DotnetGreet(string name) => "Hello, " + name;

    [ExcelFunction]
    public static string DotnetKind(object value) => value.GetType().Name;

    [ExcelFunction]
    public static object[,] DotnetTranspose(object[,] cells)
    {
        var result = new object[cells.GetLength(1), cells.GetLength(0)];
        for (int i = 0; i < cells.GetLength(0); i++)
            for (int j = 0; j < cells.GetLength(1); j++) result[j, i] = cells[i, j];
        return result;
    }

    // Asks the workbook in the middle of a call.
    [ExcelFunction]
    public static object DotnetHostSum(double a, double b) => XlCall.Excel(XlCall.xlfSum, a, b);

    [ExcelFunction(IsMacroType = true)]
    public static object DotnetRefSum([ExcelArgument(AllowReference = true)] object cells) =>
        ((object[,])((ExcelReference)cells).GetValue()).Cast<object>().OfType<double>().Sum();

    [ExcelFunction]
    public static double DotnetThrow() => throw new InvalidOperationException("no");

    [ExcelFunction]
    public static async Task<double> DotnetLater(double x)
    {
        await Task.Delay(200);
        return x * 2;
    }
}
