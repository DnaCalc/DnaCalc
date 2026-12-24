// The few calls of SQLite that the add-in needs, the same in Excel and in a page.
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

/// <summary>One database. All calls come from the spreadsheet's main thread.</summary>
public sealed class Database
{
    const string Library = "e_sqlite3";
    const int Row = 100, Done = 101, ReadOnly = 1, ReadWrite = 2, Create = 4;

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] file, out IntPtr database, int flags, IntPtr system);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr database);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern IntPtr sqlite3_errmsg(IntPtr database);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_prepare_v2(IntPtr database, byte[] sql, int length, out IntPtr statement, out IntPtr rest);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_stmt_readonly(IntPtr statement);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_step(IntPtr statement);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_finalize(IntPtr statement);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_column_count(IntPtr statement);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern IntPtr sqlite3_column_name(IntPtr statement, int column);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_column_type(IntPtr statement, int column);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern double sqlite3_column_double(IntPtr statement, int column);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern IntPtr sqlite3_column_text(IntPtr statement, int column);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_column_bytes(IntPtr statement, int column);

    static readonly Dictionary<string, Database> s_open = new Dictionary<string, Database>(StringComparer.OrdinalIgnoreCase);
    readonly IntPtr _database;

    /// <summary>The database in a file, which is only read; or, without a name, sample data in memory.</summary>
    public static Database At(string file)
    {
        file = (file ?? "").Trim();
        if (s_open.TryGetValue(file, out Database database)) return database;
#if NETFRAMEWORK
        string library = Path.Combine(Path.GetDirectoryName(ExcelDna.Integration.ExcelDnaUtil.XllPath), IntPtr.Size == 8 ? "x64" : "x86", Library + ".dll");
        if (LoadLibraryW(library) == IntPtr.Zero) throw new DllNotFoundException(library + " can't be loaded");
#else
        if (OperatingSystem.IsLinux()) FindBesideAddIn();
#endif
        if (file != "" && !File.Exists(file)) throw new FileNotFoundException("There is no file " + file);
        database = file == "" ? new Database(":memory:", ReadWrite | Create) : new Database(file, ReadOnly);
        if (file == "") Sample(database);
        else database.Tables();
        return s_open[file] = database;
    }

#if !NETFRAMEWORK
    // The add-in is one file and its assemblies are loaded from it, so .NET has no folder to find a C library in.
    static bool s_found;
    static void FindBesideAddIn()
    {
        if (s_found) return;
        s_found = true;
        // A packed add-in runs from a temporary folder, where its own name is a link to the file.
        string addIn = ExcelDna.Integration.ExcelDnaUtil.XllPath;
        string library = Path.Combine(Path.GetDirectoryName(File.ResolveLinkTarget(addIn, true)?.FullName ?? addIn), "lib" + Library + ".so");
        NativeLibrary.SetDllImportResolver(typeof(Database).Assembly, (name, assembly, search) => name == Library ? NativeLibrary.Load(library) : IntPtr.Zero);
    }
#endif

#if NETFRAMEWORK
    [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryW(string path);
#endif

    Database(string file, int flags)
    {
        if (sqlite3_open_v2(Bytes(file), out _database, flags, IntPtr.Zero) == 0) return;
        string why = Text(sqlite3_errmsg(_database));
        sqlite3_close(_database);
        throw new InvalidDataException(why);
    }

    static void Sample(Database to)
    {
        to.Run("create table orders(\"Order\" integer primary key, Customer text, Region text, Status text, Amount real)");
        to.Run(@"insert into orders with recursive n(i) as (select 1 union all select i + 1 from n where i < 200000)
            select i, 'Customer ' || (i % 97), case i % 4 when 0 then 'North' when 1 then 'South' when 2 then 'East' else 'West' end,
              case i % 3 when 0 then 'Open' when 1 then 'Paid' else 'Late' end, 100 + i % 900 from n");
        to.Run("create table jobs(Job text, Customer text, Status text, Value real, Chance real)");
        to.Run(@"insert into jobs values('Harbour gate','Marine Works','Quoted',48000,.4),('Mill roof','Oak & Sons','Won',126500,1),
            ('Depot lights','City Council','New',18250,.2),('School fence','City Council','Quoted',36400,.5),
            ('Farm pump','Van Wyk','New',9800,.2),('Clinic ramp','Health Trust','Won',22750,1),
            ('Office lift','Tower Ltd','Quoted',310000,.3),('Store shelves','Oak & Sons','New',15600,.1)");
    }

    void Run(string sql) { foreach (var _ in Rows(sql, out string[] _, mayWrite: true)) { } }

    public string[] Tables()
    {
        var names = new List<string>();
        foreach (object[] row in Rows("select name from sqlite_master where type in ('table', 'view') and name not like 'sqlite!_%' escape '!' order by name", out _)) names.Add((string)row[0]);
        return names.ToArray();
    }

    /// <summary>A look at a table that ends after so long: how many rows it saw, how many fit, and the first of those.
    /// It then speaks of a round number of rows, so that the same question mostly gets the same answer.</summary>
    public (long Seen, long Fit, bool All) Look(string table, string condition, int milliseconds, int most, List<object[]> first)
    {
        IntPtr statement = Prepare($"select {condition}, * from {table}", false);
        try
        {
            long seen = 0, fit = 0, next = 100, roundFit = 0, round = 0;
            int width = sqlite3_column_count(statement), told;
            var clock = System.Diagnostics.Stopwatch.StartNew();
            while ((told = sqlite3_step(statement)) == Row)
            {
                seen++;
                if (sqlite3_column_double(statement, 0) != 0 && fit++ < most) first.Add(Read(statement, 1, width));
                if (seen == next) (round, roundFit, next) = (seen, fit, next * 10);
                if (round > 0 && seen % 256 == 0 && clock.ElapsedMilliseconds >= milliseconds) return (round, roundFit, false);
            }
            if (told != Done) Check(told);
            return (seen, fit, true);
        }
        finally { sqlite3_finalize(statement); }
    }

    /// <summary>The rows of one query, read while they are asked for. It may not change the database.</summary>
    public IEnumerable<object[]> Rows(string sql, out string[] columns, bool mayWrite = false)
    {
        IntPtr statement = Prepare(sql, mayWrite);
        columns = new string[sqlite3_column_count(statement)];
        for (int i = 0; i < columns.Length; i++) columns[i] = Text(sqlite3_column_name(statement, i));
        return Steps(statement, columns.Length);
    }

    IntPtr Prepare(string sql, bool mayWrite)
    {
        Check(sqlite3_prepare_v2(_database, Bytes(sql), -1, out IntPtr statement, out IntPtr rest));
        if (statement == IntPtr.Zero || Marshal.ReadByte(rest) != 0 || !mayWrite && sqlite3_stmt_readonly(statement) == 0)
        {
            sqlite3_finalize(statement);
            throw new ArgumentException("This is not one query that only reads");
        }
        return statement;
    }

    IEnumerable<object[]> Steps(IntPtr statement, int width)
    {
        try
        {
            int told;
            while ((told = sqlite3_step(statement)) == Row) yield return Read(statement, 0, width);
            if (told != Done) Check(told);
        }
        finally { sqlite3_finalize(statement); }
    }

    static object[] Read(IntPtr statement, int from, int to)
    {
        var row = new object[to - from];
        for (int i = from; i < to; i++)
        {
            switch (sqlite3_column_type(statement, i))
            {
                case 1: case 2: row[i - from] = sqlite3_column_double(statement, i); break;
                case 3: row[i - from] = Text(sqlite3_column_text(statement, i), sqlite3_column_bytes(statement, i)); break;
                case 4: row[i - from] = "(binary)"; break;
                default: row[i - from] = ""; break;
            }
        }
        return row;
    }

    void Check(int told)
    {
        if (told != 0) throw new InvalidDataException(Text(sqlite3_errmsg(_database)));
    }

    static byte[] Bytes(string text) => Encoding.UTF8.GetBytes(text + "\0");

    static string Text(IntPtr at, int length = -1)
    {
        if (length < 0) for (length = 0; Marshal.ReadByte(at, length) != 0; length++) { }
        var bytes = new byte[length];
        if (length > 0) Marshal.Copy(at, bytes, 0, length);
        return Encoding.UTF8.GetString(bytes);
    }
}
