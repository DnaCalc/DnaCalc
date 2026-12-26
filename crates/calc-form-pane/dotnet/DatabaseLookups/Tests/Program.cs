using DatabaseLookups;

// Random tables with gaps; every answer is compared with a plain search through all rows.
var random = new Random(1);
int checks = 0, wrong = 0;
void Expect(bool good, string what)
{
    checks++;
    if (!good && wrong++ < 10) Console.WriteLine("WRONG: " + what);
}

for (int round = 0; round < 300; round++)
{
    int gap = round % 3 == 0 ? 200 : round % 3 == 1 ? 3 : 1;
    var rows = new List<(string Code, double Day, double Price)>();
    foreach (string code in new[] { "AA", "B", "CC", "D" })
        for (double day = random.Next(50); day < 1000; day += 1 + random.Next(gap)) rows.Add((code, day, rows.Count));
    MemoryCursor table = new(rows);
    string[] codes = ["B", "aa", "none", "D"];
    double[] days = [.. Enumerable.Range(0, 1 + random.Next(20)).Select(_ => (double)random.Next(-20, 1100))];
    foreach (bool last in new[] { false, true })
    {
        double? Plain(string code, double day)
        {
            double? found = null;
            foreach (var row in rows)
                if (string.Equals(row.Code, code, StringComparison.OrdinalIgnoreCase) && (last ? row.Day <= day : row.Day == day)) found = row.Price;
            return found;
        }
        var grid = new double?[codes.Length, days.Length];
        table.Grid(2, [.. codes.Select(c => new Key(0, c))], [.. days.Select(d => new Key(d, null))], last, (i, j, cell) => grid[i, j] = cell.Number);
        for (int i = 0; i < codes.Length; i++)
            for (int j = 0; j < days.Length; j++)
            {
                double? right = Plain(codes[i], days[j]);
                Key[] keys = [new(0, codes[i]), new(days[j], null)];
                double? one = (last ? table.SeekLast(keys) : table.Seek(keys)) ? table.Read(2).Number : null;
                Expect(one == right, $"cell {codes[i]} {days[j]} last {last}: {one}, not {right}");
                Expect(grid[i, j] == right, $"grid {codes[i]} {days[j]} last {last}: {grid[i, j]}, not {right}");
            }
    }
}

// Several calculation threads against the one thread that looks up, which is stopped and started again meanwhile.
var data = Enumerable.Range(0, 5000).Select(i => ("S" + i / 1000, (double)(i % 1000), (double)i)).ToList();
Source.Opener = _ => new MemoryCursor(data);
string from = new Source("file", "table", "", "").ToString();

int done = 0, bad = 0;
var threads = Enumerable.Range(0, 4).Select(t => new Thread(() =>
{
    for (int i = 0; i < 50000; i++)
    {
        int n = (i * 7919 + t) % 5000;
        Key[] keys = [new(0, "S" + n / 1000), new(n % 1000, null)];
        if (!OneThread.Seek(from, "Price", keys, last: false, out Cell cell) || cell.Number != n) Interlocked.Increment(ref bad);
        Interlocked.Increment(ref done);
    }
})).ToArray();
foreach (Thread t in threads) t.Start();
for (int i = 0; i < 5; i++) { Thread.Sleep(20); OneThread.Stop(); }
foreach (Thread t in threads) t.Join();
Expect(bad == 0 && done == 200000, $"{bad} of {done} lookups from four threads");
try { OneThread.Seek(from, "Nothing", [new Key(0, "S0")], false, out _); Expect(false, "a wrong field name must fail"); }
catch (SeekException e) { Expect(e.Message == "No field Nothing", e.Message); }

// The databases close when nothing is looked up, when asked, and open again by themselves.
int open = 0;
Source.Opener = _ => { Interlocked.Increment(ref open); return new MemoryCursor(data, () => Interlocked.Decrement(ref open)); };
OneThread.Stop();
OneThread.KeepOpen = 100;
bool Look() => OneThread.Seek(from, "Price", [new Key(0, "S0"), new Key(7, null)], false, out Cell cell) && cell.Number == 7;
for (int i = 0; i < 5; i++)
{
    Expect(Look() && open == 1, "open while used");
    if (i % 2 == 0) OneThread.CloseFiles(); else Thread.Sleep(400);
    Expect(open == 0, "closed after use");
}

// One calculation thread that waits for each lookup.
OneThread.KeepOpen = 10_000;
Look();
var clock = System.Diagnostics.Stopwatch.StartNew();
for (int i = 0; i < 100_000; i++) Look();
double each = clock.Elapsed.TotalMilliseconds / 100;
OneThread.Stop();
Expect(open == 0, "closed at the end");

// The main thread by itself, then together with others, then by itself again; a refresh reaches every open table.
int refreshed = 0;
Source.Opener = _ => { Interlocked.Increment(ref open); return new MemoryCursor(data, () => Interlocked.Decrement(ref open), () => Interlocked.Increment(ref refreshed)); };
Thread.Sleep(250);
OneThread.SetMain();
clock.Restart();
for (int i = 0; i < 100_000; i++) if (!Look()) Expect(false, "the main thread's own lookup");
double alone = clock.Elapsed.TotalMilliseconds / 100;
Expect(open == 1, "one table open");
var other = new Thread(() => { for (int i = 0; i < 50_000; i++) if (!Look()) Interlocked.Increment(ref bad); });
other.Start();
for (int i = 0; i < 50_000; i++) if (!Look()) Expect(false, "the main thread beside another");
other.Join();
Expect(bad == 0 && open == 2, "two threads, one table each for the main thread and for the others");
Cursors.RefreshAll();
Look();
Thread.Sleep(250);
Look();
Expect(refreshed == 2, "refreshed " + refreshed);
OneThread.KeepOpen = 50;
Thread.Sleep(100);
OneThread.CloseUnused();
Expect(open <= 1, "the main thread's table closed when unused");
Look();
OneThread.CloseFiles();
Expect(open == 0, "all closed");
Look();
OneThread.Stop();
Expect(open == 0, "all closed at the end");
Console.WriteLine($"{alone:0.0} microseconds a lookup by the main thread itself");
Console.WriteLine($"{each:0.0} microseconds a lookup from one thread");
Console.WriteLine($"{checks} checks, {wrong} wrong; 200,000 lookups from four threads");
return wrong == 0 ? 0 : 1;

/// <summary>A sorted list as a table with the key Code, Day.</summary>
internal sealed class MemoryCursor : SeekCursor
{
    private readonly List<(string Code, double Day, double Price)> _rows;
    private int _at;

    private readonly Action? _closed, _refreshed;

    public MemoryCursor(List<(string, double, double)> rows, Action? closed = null, Action? refreshed = null)
    {
        _closed = closed;
        _refreshed = refreshed;
        _rows = rows;
        KeyFields = [0, 1];
    }

    public override int Field(string name) => name == "Price" ? 2 : throw new SeekException("No field " + name);

    private static int Compare((string Code, double Day, double Price) row, ReadOnlySpan<Key> keys)
    {
        int c = string.Compare(row.Code, keys[0].Text, StringComparison.OrdinalIgnoreCase);
        return c != 0 || keys.Length < 2 ? c : row.Day.CompareTo(keys[1].Number);
    }

    protected override bool SeekCore(SeekKind kind, ReadOnlySpan<Key> keys)
    {
        int low = 0, high = _rows.Count; // the first row at or after the key
        while (low < high)
        {
            int middle = (low + high) / 2;
            if (Compare(_rows[middle], keys) < 0) low = middle + 1; else high = middle;
        }
        bool equal = low < _rows.Count && Compare(_rows[low], keys) == 0;
        _at = kind == SeekKind.AtOrBefore && !equal ? low - 1 : low;
        return kind == SeekKind.Equal ? equal : _at >= 0 && _at < _rows.Count;
    }

    public override Cell Read(int field) => field switch
    {
        0 => Cell.Of(_rows[_at].Code),
        1 => Cell.Of(_rows[_at].Day),
        _ => Cell.Of(_rows[_at].Price),
    };

    public override bool MoveNext() => ++_at < _rows.Count;
    public override void Refresh() => _refreshed?.Invoke();
    public override void Dispose() => _closed?.Invoke();
}
