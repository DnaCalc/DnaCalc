using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace DnaCalc;

public sealed record FunctionInfo(string Name, string Signature, string Description, int Fewest, int Most, bool Volatile, bool Available);
public sealed record ParameterInfo(string Name, bool Optional, bool Repeats, bool OnlyCells);

/// <summary>Excel's worksheet functions. Each is a method, `excel.PMT(...)`; <see cref="Call"/> takes a name.
/// An engine belongs to the thread that made it.</summary>
public unsafe partial class Functions : IDisposable
{
    internal nint Handle;

    public Functions(string locale = "en-US", DateTime? now = null, ulong seed = 0, bool date1904 = false)
    {
        fixed (byte* name = Encoding.UTF8.GetBytes(locale + '\0'))
        {
            Settings settings = new() { Size = (uint)sizeof(Settings), Date1904 = date1904 ? 1u : 0, Locale = name, Now = now?.ToOADate() ?? 0, Seed = seed, Utf16 = 1 };
            if (Native.dna_engine_new(&settings, out Handle) != 0) throw new DnaCalcException($"The settings are not valid: {locale}");
        }
    }

    /// <summary>Calls a worksheet function. An answer is a double, string, bool or <see cref="ExcelError"/>, or an object[,] of them.
    /// Arrays go in cells where a parameter takes only cells.</summary>
    public object Call(string function, params ReadOnlySpan<object?> arguments)
    {
        while (arguments.Length > 0 && arguments[^1] is ExcelMissing or System.Reflection.Missing) arguments = arguments[..^1];
        using Packed packed = new(arguments);
        Check(Native.dna_call(Handle, function, packed.Values, packed.Count, out Table* answer));
        return Single(answer);
    }

    public IReadOnlyList<FunctionInfo> List()
    {
        Check(Native.dna_functions(Handle, out Table* answer));
        return Rows(answer).Select(r => new FunctionInfo((string)r[0]!, (string)r[1]!, (string)r[2]!, Int(r[3]), Int(r[4]), (bool)r[5]!, (bool)r[6]!)).ToList();
    }

    public IReadOnlyList<ParameterInfo> Parameters(string function)
    {
        Check(Native.dna_parameters(Handle, function, out Table* answer));
        return Rows(answer).Select(r => new ParameterInfo((string)r[0]!, (bool)r[1]!, (bool)r[2]!, (bool)r[3]!)).ToList();
    }

    internal void Check(int status)
    {
        if (status == 4) throw new DnaCalcException("an engine works only on the thread that made it");
        if (status != 0) throw new DnaCalcException(System.Runtime.InteropServices.Marshal.PtrToStringUTF8((nint)Native.dna_last_error(Handle))!);
    }

    internal static object[,] Take(Table* answer)
    {
        try { return Unpack.Cells(answer); } finally { Native.dna_free(answer); }
    }

    internal static object Single(Table* answer)
    {
        object[,] cells = Take(answer);
        return cells.Length == 1 ? cells[0, 0] : cells;
    }

    internal static List<object[]> Rows(Table* answer)
    {
        object[,] cells = Take(answer);
        return Enumerable.Range(0, cells.GetLength(0)).Select(row => Enumerable.Range(0, cells.GetLength(1)).Select(c => cells[row, c]).ToArray()).ToList();
    }

    internal static int Int(object? number) => (int)(double)number!;

    public virtual void Dispose()
    {
        if (Handle != 0) Native.dna_engine_free(Handle);
        Handle = 0;
        GC.SuppressFinalize(this);
    }
}
