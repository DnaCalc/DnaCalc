namespace DatabaseLookups;

/// <summary>One part of an index key, as a worksheet gives it.</summary>
internal readonly record struct Key(double Number, string? Text)
{
    public bool IsText => Text is not null;
    public bool Matches(in Cell stored) => IsText
        ? stored.Text is { } t && string.Equals(t, Text, StringComparison.OrdinalIgnoreCase)
        : stored.Kind == CellKind.Number && stored.Number == Number;
}

internal enum CellKind : byte { Empty, Number, Boolean, Text }

/// <summary>A field's value as a worksheet shows it: Date/Time is its serial number, Null is empty.</summary>
internal readonly record struct Cell(CellKind Kind, double Number, string? Text)
{
    public static Cell Of(double number) => new(CellKind.Number, number, null);
    public static Cell Of(bool value) => new(CellKind.Boolean, value ? 1 : 0, null);
    public static Cell Of(string text) => new(CellKind.Text, 0, text);
}

internal sealed class SeekException(string message) : Exception(message);

/// <summary>
/// A table opened on one index and kept open. What a database engine has to provide is below this class.
/// A cursor belongs to one thread.
/// </summary>
internal abstract class SeekCursor : IDisposable
{
    /// <summary>The fields of the index's key columns, in key order.</summary>
    public int[] KeyFields { get; protected set; } = [];

    public abstract int Field(string name);
    /// <summary>Seek "=" (true: found and current), or the first record at or after the key, or the last at or before it.</summary>
    protected abstract bool SeekCore(SeekKind kind, ReadOnlySpan<Key> keys);
    public abstract Cell Read(int field);
    public abstract bool MoveNext();
    /// <summary>Let the engine see what others have written since.</summary>
    public virtual void Refresh() { }
    public abstract void Dispose();

    public bool Seek(ReadOnlySpan<Key> keys)
    {
        Check(keys.Length);
        return SeekCore(SeekKind.Equal, keys);
    }

    public bool SeekFirst(ReadOnlySpan<Key> keys)
    {
        Check(keys.Length);
        return SeekCore(SeekKind.AtOrAfter, keys);
    }

    /// <summary>The last record whose last key part is at or before the one given, all earlier parts being equal.</summary>
    public bool SeekLast(ReadOnlySpan<Key> keys)
    {
        Check(keys.Length);
        if (keys.Length != KeyFields.Length) throw new SeekException("Give every key part of the index");
        if (!SeekCore(SeekKind.AtOrBefore, keys)) return false;
        for (int i = 0; i < keys.Length - 1; i++)
            if (!keys[i].Matches(Read(KeyFields[i]))) return false; // the record before belongs to another series
        return true;
    }

    private void Check(int count)
    {
        if (count < 1 || count > KeyFields.Length) throw new SeekException($"The index has {KeyFields.Length} key parts");
    }

    /// <summary>
    /// Values for first keys against second keys. For each first key it walks along the index from one wanted second key
    /// to the next, and seeks again where many rows lie between two of them.
    /// </summary>
    public void Grid(int field, Key[] first, Key[] second, bool last, Action<int, int, Cell> put)
    {
        if (KeyFields.Length != 2) throw new SeekException("DB.GRID needs an index with two key fields; this one has " + KeyFields.Length);
        if (second.Any(k => k.IsText)) throw new SeekException("The second keys must be numbers or dates");
        int[] order = [.. Enumerable.Range(0, second.Length).OrderBy(j => second[j].Number)];
        for (int i = 0; i < first.Length; i++)
        {
            int n = 0;
            while (n < order.Length) n = Walk(field, first[i], second, order, n, last, (j, value) => put(i, j, value));
        }
    }

    private const int Patience = 30; // rows read without reaching the next wanted key; a seek costs about as much

    /// <summary>From the n-th wanted key on. Returns the first wanted key still open, or their count.</summary>
    private int Walk(int field, Key first, Key[] second, int[] order, int n, bool last, Action<int, Cell> put)
    {
        Span<Key> keys = [first, second[order[n]]];
        Cell value = default;
        bool have = last && SeekLast(keys);
        if (have) value = Read(field);
        int idle = 0;
        for (bool on = SeekFirst(keys); on && first.Matches(Read(KeyFields[0])); on = MoveNext())
        {
            double at = Read(KeyFields[1]).Number;
            int before = n;
            for (; n < order.Length && second[order[n]].Number < at; n++)
                if (have) put(order[n], value);
            if (n == order.Length) return n;
            if (last || second[order[n]].Number == at) value = Read(field);
            have = last;
            for (; !last && n < order.Length && second[order[n]].Number == at; n++) put(order[n], value);
            if (n == order.Length) return n;
            idle = n > before ? 0 : idle + 1;
            if (idle > Patience) return n;
        }
        for (; have && n < order.Length; n++) put(order[n], value);
        return order.Length;
    }
}

internal enum SeekKind { Equal, AtOrAfter, AtOrBefore }

/// <summary>Which file, table and index: the text that a cell with DB.INDEX holds.</summary>
internal sealed record Source(string File, string Table, string Index, string Stamp)
{
    /// <summary>How a source is opened. Tests put another engine here.</summary>
    internal static Func<Source, SeekCursor> Opener { get; set; } = source => new DaoCursor(source);

    public override string ToString() => string.Join("|", File, Table, Index, Stamp);

    public static Source Parse(string text)
    {
        string[] p = text.Split('|');
        return p.Length == 4 ? new(p[0], p[1], p[2], p[3]) : throw new SeekException("The first argument must be a cell with DB.INDEX");
    }

    public SeekCursor Open() => Opener(this);
}

/// <summary>
/// The open cursors. Every lookup finds its cursor here, so a file is opened once and not once per cell.
/// </summary>
internal static class Cursors
{
    private sealed class Held(SeekCursor cursor)
    {
        public readonly SeekCursor Cursor = cursor;
        public string? LastField;
        public int LastSlot;
    }

    [ThreadStatic] private static Dictionary<string, Held>? _byText;
    [ThreadStatic] private static Dictionary<Source, Held>? _bySource;
    [ThreadStatic] private static string? _lastText;
    [ThreadStatic] private static Held? _last;

    private static int _refreshes;
    [ThreadStatic] private static int _seen;

    /// <summary>Before its next lookup, each thread reads the databases again.</summary>
    public static void RefreshAll() => Interlocked.Increment(ref _refreshes);

    public static SeekCursor Get(string text) => Find(text).Cursor;

    public static SeekCursor Get(string text, string field, out int slot)
    {
        Held held = Find(text);
        if (held.LastField != field)
        {
            held.LastSlot = held.Cursor.Field(field);
            held.LastField = field;
        }
        slot = held.LastSlot;
        return held.Cursor;
    }

    private static Held Find(string text)
    {
        int asked = Volatile.Read(ref _refreshes);
        if (_seen != asked)
        {
            _seen = asked;
            foreach (Held open in _bySource?.Values ?? Enumerable.Empty<Held>()) open.Cursor.Refresh();
        }
        if (_last is not null && _lastText == text) return _last;
        _byText ??= [];
        if (!_byText.TryGetValue(text, out Held? held))
        {
            Source source = Source.Parse(text);
            _bySource ??= [];
            Source plain = source with { Stamp = "" };
            if (!_bySource.TryGetValue(plain, out held)) _bySource[plain] = held = new Held(source.Open());
            if (_byText.Count > 1000) _byText.Clear(); // texts with refresh values that are gone
            _byText[text] = held;
        }
        _lastText = text;
        return _last = held;
    }

    public static bool AnyOpen => _bySource is not null;

    /// <summary>Close what this thread holds.</summary>
    public static void CloseThread()
    {
        foreach (Held held in _bySource?.Values ?? Enumerable.Empty<Held>()) held.Cursor.Dispose();
        _bySource = null;
        _byText = null;
        _last = null;
        _lastText = null;
    }
}
