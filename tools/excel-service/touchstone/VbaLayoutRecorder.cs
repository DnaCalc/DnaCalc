using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.Json;

// Observe the worker's calls across the COM boundary without starting Excel.
public static class VbaLayoutRecorder
{
    public static void Main(string[] args)
    {
        var worker = Assembly.LoadFrom(args[0]);
        var parsed = worker.GetType("Touchstone.Excel.Json").GetMethod("Parse")
            .Invoke(null, [Console.In.ReadToEnd()]);
        var probe = worker.GetType("Touchstone.Excel.VbaPolicy").GetMethod("CheckGroup").Invoke(null, [parsed]);
        var layout = (Dictionary<string, object>)probe.GetType().GetMethod("Layout").Invoke(probe, []);
        var sheets = ((List<object>)layout["sheets"]).Cast<Dictionary<string, object>>();
        var book = new Book(sheets.Select(sheet => (string)sheet["name"]));
        var built = worker.GetType("Touchstone.Excel.Program").GetMethod("BuildLayout", BindingFlags.Static | BindingFlags.NonPublic)
            .Invoke(null, [layout, null, book]);
        var changed = (List<string>)built.GetType().GetField("Changed").GetValue(built);
        if (changed.Count != 0) throw new InvalidOperationException("Changed cells: " + string.Join(", ", changed));
        Console.WriteLine(JsonSerializer.Serialize(book.Writes));
    }

    public sealed record Write(string Sheet, string Address, string Property, object Value);

    public sealed class Book(IEnumerable<string> names)
    {
        public List<Write> Writes { get; } = [];
        public Sheets Worksheets => new(names.Select(name => new Sheet(name, Writes)).ToArray());
        public DefinedNames Names { get; } = new();
    }

    public sealed class DefinedNames
    {
        public void Add(string name, string formula) { }
    }

    public sealed class Sheets(Sheet[] sheets)
    {
        public int Count => sheets.Length;
        public Sheet Item(int oneBasedIndex) => sheets[oneBasedIndex - 1];
    }

    public sealed class Sheet(string name, List<Write> writes)
    {
        public string Name => name;
        public Ranges Range { get; } = new(name, writes);
    }

    public sealed class Ranges(string sheet, List<Write> writes)
    {
        readonly Dictionary<string, Range> ranges = new();

        public Range this[string address]
        {
            get
            {
                var ends = address.Split(':');
                var key = ends.Length == 2 && ends[0] == ends[1] ? ends[0] : address;
                if (!ranges.TryGetValue(key, out var range)) ranges[key] = range = new(sheet, address, writes);
                return range;
            }
        }
    }

    public sealed class Range(string sheet, string address, List<Write> writes)
    {
        object value;
        static object Scalar(object value) => value is ErrorWrapper error
            ? new { error = unchecked((uint)error.ErrorCode).ToString("x8") } : value;

        public object Value2
        {
            get
            {
                if (value is ErrorWrapper error) return error.ErrorCode;
                if (value is not object[,] block) return value;
                var readback = (object[,])block.Clone();
                for (int r = 0; r < block.GetLength(0); r++)
                    for (int c = 0; c < block.GetLength(1); c++)
                        if (block[r, c] is ErrorWrapper cell) readback[r, c] = cell.ErrorCode;
                return readback;
            }
            set
            {
                this.value = value;
                object trace = value is object[,] block
                    ? Enumerable.Range(0, block.GetLength(0)).Select(r =>
                        Enumerable.Range(0, block.GetLength(1)).Select(c => Scalar(block[r, c])).ToArray()).ToArray()
                    : Scalar(value);
                writes.Add(new(sheet, address, nameof(Value2), trace));
            }
        }

        public string NumberFormat { set => writes.Add(new(sheet, address, nameof(NumberFormat), value)); }
        public string Formula { set => writes.Add(new(sheet, address, nameof(Formula), value)); }
        public string Formula2 { set => writes.Add(new(sheet, address, nameof(Formula2), value)); }
    }
}
