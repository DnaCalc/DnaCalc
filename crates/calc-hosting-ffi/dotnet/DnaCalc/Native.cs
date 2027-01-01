// The C library underneath: its functions, and values to and from .NET.
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace DnaCalc;

[StructLayout(LayoutKind.Explicit, Size = 16)]
unsafe struct Value
{
    [FieldOffset(0)] public Kind Kind;
    [FieldOffset(2)] public ushort State;
    [FieldOffset(4)] public uint Length;
    [FieldOffset(8)] public double Number;
    [FieldOffset(8)] public long Integer;
    [FieldOffset(8)] public char* Text;
    [FieldOffset(8)] public Table* Array;
}

[StructLayout(LayoutKind.Sequential)]
unsafe struct Table { public uint Rows, Columns; public Value* Cells; }

[StructLayout(LayoutKind.Sequential)]
unsafe struct Settings { public uint Size, Date1904; public char* Locale; public double Now; public ulong Seed; public uint Processor, ExcelVersion; }

enum Kind : ushort { Empty, Number, Text, Bool, Error, Array, Missing, Integer, Date, Currency, Object, Range }

static unsafe partial class Native
{
    const string Lib = "dnacalc";

    // The package's own library, or the largest of the three that is installed; DNACALC_LIBRARY names another.
    static Native() => NativeLibrary.SetDllImportResolver(typeof(Native).Assembly, (name, assembly, path) =>
    {
        if (name != Lib) return 0;
        string? named = Environment.GetEnvironmentVariable("DNACALC_LIBRARY");
        if (named != null) return NativeLibrary.Load(named);
        // A program finds the package's library by its .deps.json. A PowerShell module has none, so its folders are looked in here.
        // Not RuntimeInformation.RuntimeIdentifier: the .NET of a Linux distribution says ubuntu.24.04-x64, not linux-x64.
        string system = (OperatingSystem.IsWindows() ? "win-" : "linux-") + RuntimeInformation.ProcessArchitecture.ToString().ToLowerInvariant();
        string beside = Path.Combine(Path.GetDirectoryName(assembly.Location) ?? "", "runtimes", system, "native");
        // The package's copy is dnacalc_native, because Windows takes dnacalc.dll and this assembly, DnaCalc.dll, for one name. The others
        // are the C library where somebody installed it. Only a file with our functions counts, so this assembly is never taken for it.
        foreach (string one in new[] { "dnacalc_native", "dnacalc", "dnacalc_formulas", "dnacalc_functions" })
            foreach (string place in new[] { one, Path.Combine(beside, OperatingSystem.IsWindows() ? one + ".dll" : $"lib{one}.so") })
                if (NativeLibrary.TryLoad(place, assembly, path, out nint library))
                {
                    if (NativeLibrary.TryGetExport(library, "dna_engine_new", out _)) return library;
                    NativeLibrary.Free(library);
                }
        return 0;
    });

    // dnacalc_functions.h
    [LibraryImport(Lib)] public static partial uint dna_processor(nint engine);
    [LibraryImport(Lib)] public static partial uint dna_excel_version(nint engine);
    [LibraryImport(Lib)] public static partial int dna_engine_new(Settings* settings, out nint engine);
    [LibraryImport(Lib)] public static partial int dna_engine_free(nint engine);
    [LibraryImport(Lib)] public static partial char* dna_last_error(nint engine);
    [LibraryImport(Lib)] public static partial void dna_free(Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_call(nint engine, string function, Value* arguments, uint count, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_functions(nint engine, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_parameters(nint engine, string function, out Table* answer);
    // dnacalc_formulas.h
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_new(nint engine, string text, out nint formula);
    [LibraryImport(Lib)] public static partial void dna_formula_free(nint formula);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_text(nint formula, string text);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_place(nint formula, string address);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_set(nint formula, string address, Value* cells, uint count);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_name(nint formula, string name, string meaning);
    [LibraryImport(Lib)] public static partial int dna_formula_value(nint formula, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_formula_shown(nint formula, string format, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_formula_problems(nint formula, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_formula_steps(nint formula, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_formula_part(nint formula, uint start, uint length, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_formula_reads(nint formula, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_complete(nint engine, string text, uint caret, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_call_at(nint engine, string text, uint caret, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_highlight(nint engine, string text, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_define(nint engine, string name, delegate* unmanaged[Stdcall]<nint, nint, Value*, uint, void> function, nint user);
    [LibraryImport(Lib)] public static partial int dna_convert(nint call, Value* given, uint kind, Value* converted);
    [LibraryImport(Lib)] public static partial void dna_answer(nint call, Value* value);
    // dnacalc.h
    [LibraryImport(Lib)] public static partial int dna_allow_macros(nint engine, uint level);
    [LibraryImport(Lib)] public static partial int dna_workbook_new(nint engine, out nint book);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_workbook_open(nint engine, string path, out nint book);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_workbook_save(nint book, string path);
    [LibraryImport(Lib)] public static partial int dna_workbook_close(nint book);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_enter(nint book, string address, string text);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_set(nint book, string address, Value* cells, uint count);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_get(nint book, string address, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_why(nint book, string address, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_calculate(nint book, int everything);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_workbook_formula(nint book, string cell, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_workbook_steps(nint book, string cell, out Table* answer);
    [LibraryImport(Lib, StringMarshalling = StringMarshalling.Utf16)] public static partial int dna_member(nint book, ulong target, string member, int how, Value* arguments, uint count, out Table* answer);
    [LibraryImport(Lib)] public static partial int dna_class(nint book, ulong target, out Table* answer);
    [LibraryImport(Lib)] public static partial void dna_release(nint book, ulong target);
}

/// <summary>A call that DNA Calc refused. An error in a cell is a value, an <see cref="DnaCalcError"/>.</summary>
public sealed class DnaCalcException(string message) : Exception(message);

// The values of a cell are Excel-DNA's: double, string, bool, DnaCalcError, DnaCalcEmpty, DnaCalcMissing, and object[,] for an
// array. The types have the members of those in ExcelDna.Integration. ExcelDnaNames.props gives them Excel-DNA's names too.

/// <summary>An error as a cell holds it. The first eight are Excel-DNA's.</summary>
public enum DnaCalcError : short
{
    ExcelErrorNull = 0, ExcelErrorDiv0 = 7, ExcelErrorValue = 15, ExcelErrorRef = 23, ExcelErrorName = 29, ExcelErrorNum = 36,
    ExcelErrorNA = 42, ExcelErrorGettingData = 43, ExcelErrorSpill = 45, ExcelErrorConnect = 46, ExcelErrorBlocked = 47,
    ExcelErrorUnknown = 48, ExcelErrorField = 49, ExcelErrorCalc = 50, ExcelErrorBusy = 51,
}

/// <summary>An argument left out, or a part of a formula that was not needed.</summary>
public sealed class DnaCalcMissing { public static readonly DnaCalcMissing Value = new(); DnaCalcMissing() { } public override string ToString() => "missing"; }

/// <summary>What a cell gives when its formula uses something DNA Calc cannot do yet. <see cref="DnaCalcWorkbook.Why"/> has the reason.</summary>
public sealed class DnaCalcUnsupported { public static readonly DnaCalcUnsupported Value = new(); DnaCalcUnsupported() { } public override string ToString() => "unsupported"; }

/// <summary>An empty cell. A null is written as one too.</summary>
public sealed class DnaCalcEmpty { public static readonly DnaCalcEmpty Value = new(); DnaCalcEmpty() { } public override string ToString() => ""; }

/// <summary>Values that go to a function in cells. An array does so by itself where a parameter takes only cells.</summary>
public sealed record DnaCalcCells(Array Values);

/// <summary>Values in C's form, for one call.</summary>
sealed unsafe class Packed : IDisposable
{
    readonly List<nint> _held = new();
    readonly bool _objectModel;
    public Value* Values { get; }
    public uint Count { get; }

    public Packed(ReadOnlySpan<object?> values, bool objectModel = false)
    {
        _objectModel = objectModel;
        Count = (uint)values.Length;
        Values = (Value*)Hold(16 * Math.Max(1, values.Length));
        for (int i = 0; i < values.Length; i++) Values[i] = One(values[i]);
    }

    /// <summary>What an assignment gives cells. Rows and columns keep their shape, which the cells must have; an array of one
    /// dimension fills a row or a column.</summary>
    public Packed(object? cells)
    {
        _objectModel = false;
        if (cells is Array { Rank: 1 } array) { Table table = Cells(array); Values = table.Cells; Count = table.Columns; return; }
        Values = (Value*)Hold(16);
        *Values = One(cells);
        Count = 1;
    }

    void* Hold(int bytes) { void* made = NativeMemory.AllocZeroed((nuint)bytes); _held.Add((nint)made); return made; }

    Value One(object? value)
    {
        switch (value)
        {
            case null or DnaCalcEmpty: return default;
            case double x: return new() { Kind = Kind.Number, Number = x };
            case bool x: return new() { Kind = Kind.Bool, Integer = x ? 1 : 0 };
            case string x:
                char* text = (char*)Hold(2 * x.Length + 2);
                x.CopyTo(new Span<char>(text, x.Length));
                return new() { Kind = Kind.Text, Length = (uint)x.Length, Text = text };
            case DnaCalcError x: return new() { Kind = Kind.Error, Integer = 2000 + (short)x };
            case ErrorWrapper x: return new() { Kind = Kind.Error, Integer = x.ErrorCode & 0xFFFF };
            case DateTime x: return new() { Kind = Kind.Date, Number = x.ToOADate() };
            case DnaCalcCells x: return OfTable(Kind.Range, x.Values);
            case Array x: return OfTable(Kind.Array, x);
            case DnaCalcMissing or System.Reflection.Missing: return new() { Kind = Kind.Missing };
            case int x when _objectModel: return new() { Kind = Kind.Integer, Integer = x };
            case ObjectNumber x: return new() { Kind = Kind.Object, Integer = (long)x.Number };
            // The values of an Excel-DNA function, passed on as they came.
            case Enum x when x.GetType().FullName == "ExcelDna.Integration.ExcelError": return new() { Kind = Kind.Error, Integer = 2000 + Convert.ToInt32(x) };
            case var x when x.GetType().FullName == "ExcelDna.Integration.ExcelEmpty": return default;
            case var x when x.GetType().FullName == "ExcelDna.Integration.ExcelMissing": return new() { Kind = Kind.Missing };
            case Enum: goto default;
            // Two whole numbers must not become one.
            case long x when (Int128)(double)x != x: throw TooLong(x);
            case ulong x when (Int128)(double)x != x: throw TooLong(x);
            case IConvertible x: return new() { Kind = Kind.Number, Number = x.ToDouble(null) };
            default: throw new ArgumentException($"A {value.GetType()} is no value of Excel.");
        }
    }

    static ArgumentException TooLong(object number) => new($"{number} has more digits than a number in a cell holds; give it as a text.");

    Value OfTable(Kind kind, Array array)
    {
        Table* table = (Table*)Hold(sizeof(Table));
        *table = Cells(array);
        return new() { Kind = kind, Array = table };
    }

    Table Cells(Array array)
    {
        if (array.Rank > 2 || array.Length == 0) throw new ArgumentException("An array has one or two dimensions, and at least one value.");
        // A flat array is a row, as in Excel-DNA, VBA and Excel's object model.
        bool flat = array.Rank == 1;
        int rows = flat ? 1 : array.GetLength(0), columns = flat ? array.Length : array.GetLength(1);
        Value* cells = (Value*)Hold(16 * array.Length), next = cells;
        if (array is double[,] or double[])
            fixed (byte* numbers = &MemoryMarshal.GetArrayDataReference(array))
                for (int i = 0; i < array.Length; i++) *next++ = new() { Kind = Kind.Number, Number = ((double*)numbers)[i] };
        else
            foreach (object? one in array) *next++ = One(one);
        return new() { Rows = (uint)rows, Columns = (uint)columns, Cells = cells };
    }

    public void Dispose() { foreach (nint one in _held) NativeMemory.Free((void*)one); _held.Clear(); }
}

readonly record struct ObjectNumber(ulong Number);

static unsafe class Unpack
{
    public static object One(in Value v) => v.Kind switch
    {
        Kind.Number => v.Number,
        Kind.Text => new string(v.Text, 0, (int)v.Length),
        Kind.Bool => v.Integer != 0,
        Kind.Error => (DnaCalcError)(v.Integer - 2000),
        Kind.Array or Kind.Range => Cells(v.Array),
        Kind.Missing => DnaCalcMissing.Value,
        Kind.Empty when v.State == 4 => DnaCalcUnsupported.Value,
        Kind.Integer => (int)v.Integer,
        Kind.Date => DateTime.FromOADate(v.Number),
        Kind.Currency => v.Integer / 10000m,
        Kind.Object => new ObjectNumber((ulong)v.Integer),
        _ => DnaCalcEmpty.Value,
    };

    public static object[,] Cells(Table* table)
    {
        var made = new object[table->Rows, table->Columns];
        Value* next = table->Cells;
        for (int row = 0; row < made.GetLength(0); row++)
            for (int column = 0; column < made.GetLength(1); column++) made[row, column] = One(*next++);
        return made;
    }
}
