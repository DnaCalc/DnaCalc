using System.Threading.Tasks;
using ExcelDna.Integration;

namespace ExcelDnaTestAddIn
{
    public static class Functions
    {
        [ExcelFunction(Name = "DnaAdd")]
        public static double Add(double a, double b) => a + b;

        [ExcelFunction(Name = "DnaGreet")]
        public static string Greet(string name) => "Hello, " + name;

        [ExcelFunction(Name = "DnaSumRange")]
        public static double SumRange(double[,] values)
        {
            double sum = 0;
            foreach (double v in values) sum += v;
            return sum;
        }

        [ExcelFunction(Name = "DnaSquares")]
        public static object[,] Squares(double n)
        {
            int count = (int)n;
            var result = new object[count, 2];
            for (int i = 0; i < count; i++) { result[i, 0] = i + 1; result[i, 1] = (double)((i + 1) * (i + 1)); }
            return result;
        }

        [ExcelFunction(Name = "DnaDivide")]
        public static object Divide(double a, double b) => b == 0 ? ExcelError.ExcelErrorDiv0 : (object)(a / b);

        [ExcelFunction(Name = "DnaOptional")]
        public static string Optional(string text, [ExcelArgument(Name = "suffix")] string suffix = "!") => text + suffix;

        // Native async: the last parameter is an ExcelAsyncHandle (registered as type X); the result comes back by xlAsyncReturn.
        [ExcelFunction(Name = "DnaAsyncDouble")]
        public static void AsyncDouble(double x, ExcelAsyncHandle handle)
        {
            Task.Run(async () => { await Task.Delay(50); handle.SetResult(x * 2); });
        }

        // ExcelAsyncUtil.QueueAsMacro from a worksheet function: the action runs later, as a macro in a command frame the host
        // opens on its main thread (Excel runs it after the calculation), so XlCall works in it. DnaQueueEval queues an
        // xlfGetWorkspace item of the number; DnaQueuedResult reads what the action got (or "none" before it ran).
        static object _queued = "none";
        [ExcelFunction(Name = "DnaQueueWorkspace")]
        public static string QueueEval(double item)
        {
            ExcelAsyncUtil.QueueAsMacro(() => { _queued = XlCall.Excel(XlCall.xlfGetWorkspace, item); });
            return "queued";
        }

        [ExcelFunction(Name = "DnaQueuedResult", IsVolatile = true)]
        public static object QueuedResult() => _queued;

        [ExcelFunction(Name = "DnaKind")]
        public static string Kind(object arg)
        {
            if (arg is double) return "number";
            if (arg is string) return "text";
            if (arg is bool) return "logical";
            if (arg is ExcelError) return "error";
            if (arg is ExcelMissing) return "missing";
            if (arg is ExcelEmpty) return "empty";
            return arg == null ? "null" : arg.GetType().Name;
        }
    }
}
