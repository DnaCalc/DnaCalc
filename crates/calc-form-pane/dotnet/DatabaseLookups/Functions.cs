using ExcelDna.Integration;

namespace DatabaseLookups;

/// <summary>
/// Lookups in an Access database straight through a table's index. A cell with DB.INDEX names the table and the index; the
/// other functions take that cell.
/// </summary>
public static class Functions
{
    private const string Category = "Database";
    private static string _error = "";

    // Not thread-safe and of macro type, because it asks Excel for the workbook's folder.
    [ExcelFunction(Name = "DB.INDEX", Category = Category, IsMacroType = true, Description = "Opens a table on one of its indexes, for the other DB functions to look in")]
    public static object Index(
        [ExcelArgument(Name = "file", Description = "is the Access database; a name without a folder is looked for beside this workbook")] string file,
        [ExcelArgument(Name = "table", Description = "is the table")] string table,
        [ExcelArgument(Name = "index", Description = "is the index; the primary key when left out")] string index,
        [ExcelArgument(Name = "refresh", Description = "is any value; change it to read the database again")] object refresh) => Run(() =>
    {
        if (file.Contains('|') || table.Contains('|') || index.Contains('|')) throw new SeekException("Names with | are not supported");
        string stamp = refresh is ExcelMissing or ExcelEmpty ? "" : Convert.ToString(refresh, System.Globalization.CultureInfo.InvariantCulture)!.Replace('|', '/');
        string path = Path.IsPathRooted(file) ? file : Path.Combine(WorkbookFolder(), file);
        if (!File.Exists(path)) throw new SeekException("No file " + path);
        string reference = new Source(path, table, index, stamp).ToString();
        Cursors.RefreshAll();
        OneThread.Run(() => Cursors.Get(reference)); // a wrong name shows here, once, and not in every lookup
        return reference;
    });

    private static string WorkbookFolder()
    {
        if (XlCall.TryExcel(XlCall.xlfCaller, out object caller) == XlCall.XlReturn.XlReturnSuccess && caller is ExcelReference cell
            && XlCall.TryExcel(XlCall.xlSheetNm, out object sheet, cell) == XlCall.XlReturn.XlReturnSuccess
            && XlCall.TryExcel(XlCall.xlfGetDocument, out object found, 2, sheet) == XlCall.XlReturn.XlReturnSuccess && found is string folder)
            return folder.StartsWith("http", StringComparison.OrdinalIgnoreCase)
                ? throw new SeekException("The workbook is on a web address, so give the database's whole path") : folder;
        throw new SeekException("Save the workbook first, or give the database's whole path");
    }

    [ExcelFunction(Name = "DB.SEEK", Category = Category, IsThreadSafe = true, Description = "The field's value in the record with exactly this key; #N/A when there is none")]
    public static object Seek(
        [ExcelArgument(Name = "from", Description = "is a cell with DB.INDEX")] string from,
        [ExcelArgument(Name = "field", Description = "is the field to return")] string field,
        [ExcelArgument(Name = "key1", Description = "is the first part of the key")] object key1,
        [ExcelArgument(Name = "key2", Description = "is the second part")] object key2,
        [ExcelArgument(Name = "key3", Description = "is the third part")] object key3) => One(from, field, key1, key2, key3, last: false);

    [ExcelFunction(Name = "DB.SEEKLAST", Category = Category, IsThreadSafe = true, Description = "The field's value in the last record at or before the last key part, the earlier parts being equal")]
    public static object SeekLast(
        [ExcelArgument(Name = "from", Description = "is a cell with DB.INDEX")] string from,
        [ExcelArgument(Name = "field", Description = "is the field to return")] string field,
        [ExcelArgument(Name = "key1", Description = "is the first part of the key")] object key1,
        [ExcelArgument(Name = "key2", Description = "is the second part")] object key2,
        [ExcelArgument(Name = "key3", Description = "is the third part")] object key3) => One(from, field, key1, key2, key3, last: true);

    [ExcelFunction(Name = "DB.GRID", Category = Category, IsThreadSafe = true, Description = "A whole block of values in one array formula: first keys against second keys")]
    public static object Grid(
        [ExcelArgument(Name = "from", Description = "is a cell with DB.INDEX")] string from,
        [ExcelArgument(Name = "field", Description = "is the field to return")] string field,
        [ExcelArgument(Name = "firsts", Description = "is a row or column of first key parts")] object[,] firsts,
        [ExcelArgument(Name = "seconds", Description = "is a column or row of second key parts, numbers or dates")] object[,] seconds,
        [ExcelArgument(Name = "last", Description = "is TRUE for the last value at or before each second key")] bool last) => Run(() => OneThread.Run(() =>
    {
        Key[] first = Keys(firsts), second = Keys(seconds);
        bool down = firsts.GetLength(1) == 1 && firsts.GetLength(0) > 1 || seconds.GetLength(0) == 1; // first keys down the side
        var result = new object[down ? first.Length : second.Length, down ? second.Length : first.Length];
        object none = ExcelError.ExcelErrorNA;
        for (int i = 0; i < result.GetLength(0); i++)
            for (int j = 0; j < result.GetLength(1); j++) result[i, j] = none;
        SeekCursor rows = Cursors.Get(from, field, out int slot);
        rows.Grid(slot, first, second, last, (i, j, cell) => result[down ? i : j, down ? j : i] = Show(cell));
        return (object)result;
    }));

    [ExcelFunction(Name = "DB.LASTERROR", Category = Category, IsVolatile = true, Description = "Why the latest DB function to fail failed")]
    public static string LastError() => _error;

    internal static void Report(string message) => _error = message;

    private static object One(string from, string field, object key1, object key2, object key3, bool last)
    {
        try
        {
            Span<Key> keys = [default, default, default];
            keys[0] = ToKey(key1);
            int count = 1;
            if (key2 is not ExcelMissing) keys[count++] = ToKey(key2);
            if (key3 is not ExcelMissing) keys[count++] = ToKey(key3);
            keys = keys[..count];
            return OneThread.Seek(from, field, keys, last, out Cell cell) ? Show(cell) : ExcelError.ExcelErrorNA;
        }
        catch (Exception e)
        {
            _error = e.Message;
            return ExcelError.ExcelErrorValue;
        }
    }

    private static object Run(Func<object> work)
    {
        try
        {
            return work();
        }
        catch (Exception e)
        {
            _error = e.Message;
            return ExcelError.ExcelErrorValue;
        }
    }

    private static Key[] Keys(object[,] cells)
    {
        if (cells.GetLength(0) > 1 && cells.GetLength(1) > 1) throw new SeekException("Give the keys as one row or one column");
        var keys = new Key[cells.Length];
        int i = 0;
        foreach (object cell in cells) keys[i++] = ToKey(cell);
        return keys;
    }

    private static Key ToKey(object value) => value switch
    {
        double number => new Key(number, null),
        string text => new Key(0, text),
        bool flag => new Key(flag ? 1 : 0, null),
        _ => throw new SeekException("A key is a number, a date or a text"),
    };

    private static object Show(in Cell cell) => cell.Kind switch
    {
        CellKind.Number => cell.Number,
        CellKind.Text => cell.Text!,
        CellKind.Boolean => cell.Number != 0,
        _ => "",
    };
}

public sealed class AddIn : IExcelAddIn
{
#if NETFRAMEWORK
    private Microsoft.Office.Interop.Excel.Application? _excel;
    private readonly System.Windows.Forms.Timer _timer = new() { Interval = 5000 };
#endif

    public void AutoOpen()
    {
        if (!OperatingSystem.IsWindows()) return;
        Dao.FindEngine();
        OneThread.SetMain();
#if NETFRAMEWORK
        Listen();
        _timer.Tick += (_, _) =>
        {
            if (_excel is null && _tries < 5) Listen();
            OneThread.CloseUnused();
        };
        _timer.Start();
#endif
    }

#if NETFRAMEWORK
    private int _tries;

    /// <summary>Excel does not call AutoClose when it quits, but it does close the workbooks first.</summary>
    private void Listen()
    {
        _tries++;
        try
        {
            var excel = (Microsoft.Office.Interop.Excel.Application)ExcelDnaUtil.Application;
            excel.WorkbookBeforeClose += CloseFiles;
            _excel = excel;
        }
        catch (Exception e)
        {
            Functions.Report("The databases close only when unused for a while: " + e.Message);
        }
    }
#endif

    public void AutoClose()
    {
#if NETFRAMEWORK
        _timer.Dispose();
        if (_excel is not null) _excel.WorkbookBeforeClose -= CloseFiles;
#endif
        OneThread.Stop();
    }

#if NETFRAMEWORK
    private static void CloseFiles(Microsoft.Office.Interop.Excel.Workbook book, ref bool cancel) => OneThread.CloseFiles();
#endif
}
