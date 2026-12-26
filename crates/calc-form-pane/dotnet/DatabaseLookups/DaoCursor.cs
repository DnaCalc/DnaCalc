using System.Runtime.InteropServices;

namespace DatabaseLookups;

/// <summary>The Windows x64 VARIANT.</summary>
[StructLayout(LayoutKind.Explicit, Size = 24)]
internal struct Variant
{
    [FieldOffset(0)] public ushort Type;
    [FieldOffset(8)] public long Long;
    [FieldOffset(8)] public double Double;
    [FieldOffset(8)] public float Single;
    [FieldOffset(8)] public nint Pointer;

    public static Variant Of(int value) => new() { Type = 3, Long = (uint)value };
    public static Variant Of(double value) => new() { Type = 5, Double = value };
    public static Variant OfDate(double value) => new() { Type = 7, Double = value };
    public static Variant Of(bool value) => new() { Type = 11, Long = value ? 0xFFFF : 0 };
    /// <summary>An omitted optional argument.</summary>
    public static readonly Variant Missing = new() { Type = 10, Long = 0x80020004 };
}

/// <summary>
/// DAO called through its interfaces' tables, as early-bound VBA calls it. The offsets are those of the DAO type library
/// (documented interfaces _DBEngine, Database, Recordset, Fields, _Field), of the Access database engine (ACE).
/// </summary>
internal static unsafe partial class Dao
{
    public static readonly Guid ClassId = new("CD7791B9-43FD-42C5-AE42-8DD2811F0419"); // DAO.DBEngine.120
    private static readonly Guid IidEngine = new("00000021-0000-0010-8000-00AA006D2EA4");
    private static readonly Guid IidDatabase = new("00000071-0000-0010-8000-00AA006D2EA4");
    private static readonly Guid IidRecordset = new("00000031-0000-0010-8000-00AA006D2EA4");
    private static readonly Guid IidFields = new("00000053-0000-0010-8000-00AA006D2EA4");
    private static readonly Guid IidField = new("00000051-0000-0010-8000-00AA006D2EA4");
    private static readonly object Gate = new();
    private static nint _factoryExport;

    [DllImport("ole32.dll")] private static extern int CoCreateInstance(in Guid clsid, nint outer, uint context, in Guid iid, out nint result);
    [DllImport("ole32.dll")] public static extern int CoInitializeEx(nint reserved, uint kind);
    [DllImport("oleaut32.dll")] public static extern int VariantClear(Variant* v);
    [DllImport("oleaut32.dll")] private static extern int VariantChangeType(Variant* to, Variant* from, ushort flags, ushort type);
    [DllImport("oleaut32.dll", CharSet = CharSet.Unicode)] public static extern nint SysAllocString(string text);
    [DllImport("oleaut32.dll")] public static extern void SysFreeString(nint text);
    [DllImport("oleaut32.dll")] private static extern int GetErrorInfo(uint reserved, out nint info);
    [DllImport("kernel32.dll", CharSet = CharSet.Ansi)] private static extern nint GetProcAddress(nint module, string name);
    [DllImport("kernel32.dll", SetLastError = true)] private static extern int GetModuleHandleExW(uint flags, nint address, out nint module);

    public static nint Entry(nint o, int offset) => (*(nint**)o)[offset / 8];
    public static void Release(ref nint o)
    {
        if (o != 0) ((delegate* unmanaged[Stdcall]<nint, uint>)Entry(o, 16))(o);
        o = 0;
    }

    public static void Check(int hr, string what)
    {
        if (hr >= 0) return;
        string text = "";
        if (GetErrorInfo(0, out nint info) == 0 && info != 0)
        {
            nint words = 0;
            if (((delegate* unmanaged[Stdcall]<nint, nint*, int>)Entry(info, 40))(info, &words) >= 0 && words != 0) // IErrorInfo.GetDescription
            {
                text = Marshal.PtrToStringBSTR(words);
                SysFreeString(words);
            }
            Release(ref info);
        }
        throw new SeekException($"{what}: 0x{(uint)hr:X8} {text}");
    }

    private static nint As(nint o, Guid iid, string what)
    {
        nint typed = 0;
        int hr = ((delegate* unmanaged[Stdcall]<nint, Guid*, nint*, int>)Entry(o, 0))(o, &iid, &typed);
        Release(ref o);
        Check(hr, what);
        return typed;
    }

    /// <summary>
    /// A DBEngine made on the calling thread. The first ACE engine comes from ordinary COM creation, on a thread with a
    /// single-threaded apartment (Excel's main thread). Every other one comes from the same module's class factory, so a
    /// calculation thread gets an object of its own and never a proxy to one on a thread that is busy.
    /// </summary>
    public static nint CreateEngine()
    {
        nint export;
        lock (Gate)
        {
            if (_factoryExport == 0)
            {
                int hrFirst = CoCreateInstance(ClassId, 0, 1, IidEngine, out nint first);
                if ((uint)hrFirst is 0x80040154 or 0x8007007E or 0x800700C1)
                    throw new SeekException("Microsoft's Access database engine is not on this computer, or not for 64-bit programs");
                Check(hrFirst, "Start the Access database engine");
                // From the address of one of its own entries: which module answered. It stays loaded.
                if (GetModuleHandleExW(4, Entry(first, 0), out nint module) != 0) _factoryExport = GetProcAddress(module, "DllGetClassObject");
                return first;
            }
            _ = CoInitializeEx(0, 2); // DAO wants a thread with a single-threaded apartment
            export = _factoryExport;
        }
        Guid clsid = ClassId, iidFactory = new("00000001-0000-0000-C000-000000000046"), iid = IidEngine;
        nint factory = 0, made = 0;
        Check(((delegate* unmanaged[Stdcall]<Guid*, Guid*, nint*, int>)export)(&clsid, &iidFactory, &factory), "DllGetClassObject");
        int hr = ((delegate* unmanaged[Stdcall]<nint, nint, Guid*, nint*, int>)Entry(factory, 24))(factory, 0, &iid, &made);
        Release(ref factory);
        Check(hr, "Create DBEngine");
        return made;
    }

    /// <summary>On Excel's main thread, before any calculation thread asks: find ACE's DAO.</summary>
    public static void FindEngine()
    {
        try
        {
            nint engine = CreateEngine();
            Release(ref engine);
        }
        catch (SeekException)
        {
            // Not here: DB.INDEX says so when a workbook asks for it.
        }
    }

    public static nint OpenDatabase(nint engine, string file, bool exclusive, bool readOnly)
    {
        nint name = SysAllocString(file), db = 0;
        int hr = ((delegate* unmanaged[Stdcall]<nint, nint, Variant, Variant, Variant, nint*, int>)Entry(engine, 176))(engine, name, Variant.Of(exclusive), Variant.Of(readOnly), Variant.Missing, &db);
        SysFreeString(name);
        Check(hr, "OpenDatabase");
        return As(db, IidDatabase, "Database");
    }

    /// <summary>DBEngine.Idle dbRefreshCache: read again what other programs wrote.</summary>
    public static void RefreshCache(nint engine) => Check(((delegate* unmanaged[Stdcall]<nint, Variant, int>)Entry(engine, 136))(engine, Variant.Of(8)), "Idle");
    public static void CloseDatabase(nint db) => ((delegate* unmanaged[Stdcall]<nint, int>)Entry(db, 176))(db);

    public static nint OpenRecordset(nint db, string source, int type, int options)
    {
        nint name = SysAllocString(source), rs = 0;
        int hr = ((delegate* unmanaged[Stdcall]<nint, nint, Variant, Variant, Variant, nint*, int>)Entry(db, 376))(db, name, Variant.Of(type), options == 0 ? Variant.Missing : Variant.Of(options), Variant.Missing, &rs);
        SysFreeString(name);
        Check(hr, "OpenRecordset");
        return As(rs, IidRecordset, "Recordset");
    }

    public static void SetIndex(nint rs, string index)
    {
        nint name = SysAllocString(index);
        int hr = ((delegate* unmanaged[Stdcall]<nint, nint, int>)Entry(rs, 136))(rs, name);
        SysFreeString(name);
        Check(hr, "Index " + index);
    }

    public static nint Field(nint rs, string name)
    {
        nint fields = 0, field = 0;
        Check(((delegate* unmanaged[Stdcall]<nint, nint*, int>)Entry(rs, 360))(rs, &fields), "Fields");
        fields = As(fields, IidFields, "Fields");
        var item = new Variant { Type = 8, Pointer = SysAllocString(name) };
        int hr = ((delegate* unmanaged[Stdcall]<nint, Variant, nint*, int>)Entry(fields, 96))(fields, item, &field);
        SysFreeString(item.Pointer);
        Release(ref fields);
        Check(hr, "Field " + name);
        return As(field, IidField, "Field");
    }

    public static short FieldType(nint field)
    {
        short type;
        Check(((delegate* unmanaged[Stdcall]<nint, short*, int>)Entry(field, 72))(field, &type), "Type");
        return type;
    }

    public static void Value(nint field, Variant* value) => Check(((delegate* unmanaged[Stdcall]<nint, Variant*, int>)Entry(field, 136))(field, value), "Value");
    public static void CloseRecordset(nint rs) => ((delegate* unmanaged[Stdcall]<nint, int>)Entry(rs, 392))(rs);

    public static void Seek(nint rs, nint comparison, Variant* k)
    {
        Variant m = Variant.Missing;
        Check(((delegate* unmanaged[Stdcall]<nint, nint, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, Variant, int>)Entry(rs, 488))(
            rs, comparison, k[0], k[1], k[2], k[3], m, m, m, m, m, m, m, m, m), "Seek");
    }

    private static bool Flag(nint rs, int offset, string what)
    {
        short flag;
        Check(((delegate* unmanaged[Stdcall]<nint, short*, int>)Entry(rs, offset))(rs, &flag), what);
        return flag != 0;
    }

    public static bool NoMatch(nint rs) => Flag(rs, 184, "NoMatch");
    public static bool Eof(nint rs) => Flag(rs, 104, "EOF");
    public static void MoveNext(nint rs) => Check(((delegate* unmanaged[Stdcall]<nint, int>)Entry(rs, 472))(rs), "MoveNext");

    public static Cell ToCell(Variant* v)
    {
        switch (v->Type)
        {
            case 0 or 1: return default;
            case 2: return Cell.Of((double)(short)v->Long);
            case 3: return Cell.Of((double)(int)v->Long);
            case 4: return Cell.Of((double)v->Single);
            case 5 or 7: return Cell.Of(v->Double);
            case 6: return Cell.Of(v->Long / 10000.0);
            case 8: return Cell.Of(v->Pointer == 0 ? "" : Marshal.PtrToStringBSTR(v->Pointer));
            case 11: return Cell.Of((short)v->Long != 0);
            case 17: return Cell.Of((double)(byte)v->Long);
            default:
                Variant number = default;
                Check(VariantChangeType(&number, v, 0, 5), "Value as a number");
                return Cell.Of(number.Double);
        }
    }

    // ---- The few members read by name, when a cursor opens ----

    [StructLayout(LayoutKind.Sequential)]
    private struct Arguments { public Variant* Values; public int* Names; public uint Count, NameCount; }

    private static Variant Get(nint o, string member, params Variant[] arguments)
    {
        Guid none = default;
        int id = 0;
        fixed (char* text = member)
        {
            char* names = text;
            Check(((delegate* unmanaged[Stdcall]<nint, Guid*, char**, uint, uint, int*, int>)Entry(o, 40))(o, &none, &names, 1, 1033, &id), member);
        }
        Variant result = default;
        fixed (Variant* values = arguments)
        {
            var a = new Arguments { Values = values, Count = (uint)arguments.Length };
            Check(((delegate* unmanaged[Stdcall]<nint, int, Guid*, uint, ushort, Arguments*, Variant*, void*, uint*, int>)Entry(o, 48))(o, id, &none, 1033, 3, &a, &result, null, null), member);
        }
        return result;
    }

    /// <summary>The index's name (the primary key's when none is given) and its fields' names.</summary>
    public static (string Name, string[] Fields) IndexFields(nint db, string table, string index)
    {
        var name = new Variant { Type = 8, Pointer = SysAllocString(table) };
        nint tables = Get(db, "TableDefs").Pointer;
        nint definition;
        try
        {
            definition = Get(tables, "Item", name).Pointer;
        }
        catch (SeekException)
        {
            Release(ref tables);
            throw new SeekException("No table " + table);
        }
        finally
        {
            SysFreeString(name.Pointer);
        }
        nint indexes = Get(definition, "Indexes").Pointer;
        int count = (short)Get(indexes, "Count").Long;
        string found = "";
        string[] fields = [];
        for (int i = 0; i < count && fields.Length == 0; i++)
        {
            nint one = Get(indexes, "Item", Variant.Of(i)).Pointer;
            Variant v = Get(one, "Name");
            string here = Marshal.PtrToStringBSTR(v.Pointer);
            VariantClear(&v);
            bool primary = (short)Get(one, "Primary").Long != 0;
            if (index.Length == 0 ? primary : string.Equals(here, index, StringComparison.OrdinalIgnoreCase))
            {
                found = here;
                nint parts = Get(one, "Fields").Pointer; // a collection, answered as an object
                fields = new string[(short)Get(parts, "Count").Long];
                for (int k = 0; k < fields.Length; k++)
                {
                    nint part = Get(parts, "Item", Variant.Of(k)).Pointer;
                    Variant n = Get(part, "Name");
                    fields[k] = Marshal.PtrToStringBSTR(n.Pointer);
                    VariantClear(&n);
                    Release(ref part);
                }
                Release(ref parts);
            }
            Release(ref one);
        }
        Release(ref indexes);
        Release(ref definition);
        Release(ref tables);
        return fields.Length > 0 ? (found, fields) : throw new SeekException(index.Length > 0 ? $"No index {index} on table {table}" : $"Table {table} has no primary key: name an index");
    }
}

/// <summary>A table-type recordset with its Index set, held open: Recordset.Seek, then Field.Value of a held Field.</summary>
internal sealed unsafe class DaoCursor : SeekCursor
{
    private static readonly string[] Comparisons = ["=", ">=", "<="];
    private readonly Source _source;
    private readonly nint[] _comparisons = [.. Comparisons.Select(Dao.SysAllocString)];
    private readonly string?[] _keyTexts = new string?[4];
    private readonly nint[] _keyStrings = new nint[4];
    private readonly List<(string Name, nint Field, short Type)> _fields = [];
    private readonly string[] _keyNames = [];
    private nint _engine, _db, _rows;

    public DaoCursor(Source source)
    {
        _source = source;
        try
        {
            _engine = Dao.CreateEngine();
            _db = Dao.OpenDatabase(_engine, source.File, exclusive: false, readOnly: true);
            (string index, _keyNames) = Dao.IndexFields(_db, source.Table, source.Index);
            if (_keyNames.Length > 4) throw new SeekException("An index of at most four key fields can be used");
            _rows = OpenTable();
            Dao.SetIndex(_rows, index);
            KeyFields = [.. _keyNames.Select(Field)];
        }
        catch
        {
            Dispose(); // else the database stays open
            throw;
        }
    }

    private nint OpenTable()
    {
        try
        {
            return Dao.OpenRecordset(_db, _source.Table, 1, 0); // dbOpenTable
        }
        catch (SeekException e)
        {
            throw new SeekException($"Table {_source.Table} can't be used for lookups. For a linked table, name the file that holds it. ({e.Message})");
        }
    }

    public override int Field(string name)
    {
        int i = _fields.FindIndex(f => string.Equals(f.Name, name, StringComparison.OrdinalIgnoreCase));
        if (i >= 0) return i;
        nint field;
        try
        {
            field = Dao.Field(_rows, name);
        }
        catch (SeekException)
        {
            throw new SeekException($"No field {name} in table {_source.Table}");
        }
        _fields.Add((name, field, Dao.FieldType(field)));
        return _fields.Count - 1;
    }

    protected override bool SeekCore(SeekKind kind, ReadOnlySpan<Key> keys)
    {
        Variant* k = stackalloc Variant[4];
        for (int i = 0; i < 4; i++) k[i] = i < keys.Length ? Convert(i, keys[i]) : Variant.Missing;
        Dao.Seek(_rows, _comparisons[(int)kind], k);
        return !Dao.NoMatch(_rows);
    }

    private Variant Convert(int part, in Key key)
    {
        if (key.Text is { } text)
        {
            if (!ReferenceEquals(_keyTexts[part], text) && _keyTexts[part] != text)
            {
                Dao.SysFreeString(_keyStrings[part]);
                _keyStrings[part] = Dao.SysAllocString(text);
                _keyTexts[part] = text;
            }
            return new Variant { Type = 8, Pointer = _keyStrings[part] };
        }
        double n = key.Number;
        return _fields[KeyFields.Length > part ? KeyFields[part] : part].Type switch
        {
            8 => Variant.OfDate(n),
            2 or 3 or 4 when n == Math.Floor(n) && Math.Abs(n) <= int.MaxValue => Variant.Of((int)n),
            _ => Variant.Of(n),
        };
    }

    public override Cell Read(int field)
    {
        Variant value = default;
        Dao.Value(_fields[field].Field, &value);
        Cell cell = Dao.ToCell(&value);
        if (value.Type >= 8) Dao.VariantClear(&value);
        return cell;
    }

    public override bool MoveNext()
    {
        Dao.MoveNext(_rows);
        return !Dao.Eof(_rows);
    }

    public override void Refresh() => Dao.RefreshCache(_engine);

    public override void Dispose()
    {
        for (int i = 0; i < _fields.Count; i++)
        {
            nint field = _fields[i].Field;
            Dao.Release(ref field);
        }
        _fields.Clear();
        if (_rows != 0) Dao.CloseRecordset(_rows);
        Dao.Release(ref _rows);
        if (_db != 0) Dao.CloseDatabase(_db);
        Dao.Release(ref _db);
        Dao.Release(ref _engine);
        foreach (nint text in _comparisons.Concat(_keyStrings)) Dao.SysFreeString(text);
        Array.Clear(_keyStrings);
        Array.Clear(_comparisons);
    }
}
