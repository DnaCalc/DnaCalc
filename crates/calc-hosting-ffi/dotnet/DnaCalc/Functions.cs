using System;
using System.Collections.Generic;
using System.Linq;

namespace DnaCalc;

public sealed record DnaCalcFunctionInfo(string Name, string Signature, string Description, int Fewest, int Most, bool Volatile, bool Available);
public sealed record DnaCalcParameterInfo(string Name, bool Optional, bool Repeats, bool OnlyCells);

/// <summary>Whose processor's last bits the answers have. Intel's and AMD's differ in Excel's logarithms, powers, exponentials
/// and trigonometry, mostly in the last bit. An engine keeps its choice for life; a workbook's file does not remember it.</summary>
public enum DnaCalcProcessor
{
    /// <summary>This machine's own where the library can use it, as Excel does; otherwise the model of AMD's.</summary>
    Default,
    /// <summary>This machine's own processor.</summary>
    This,
    /// <summary>A model of Intel's, the same on every machine: very close, not exact.</summary>
    Intel,
    /// <summary>A model of AMD's, the same on every machine.</summary>
    Amd,
}

/// <summary>Excel's worksheet functions. Each is a method, `excel.PMT(...)`; <see cref="Call"/> takes a name.
/// An engine belongs to the thread that made it. `excelVersion` is the version of Excel whose answers it gives, by Microsoft's
/// name for it, 2611 for one; 0 is the newest that DNA Calc knows.</summary>
public unsafe partial class DnaCalcFunctions : IDisposable
{
    internal nint Handle;

    public DnaCalcFunctions(string locale = "en-US", DateTime? now = null, ulong seed = 0, bool date1904 = false, DnaCalcProcessor processor = DnaCalcProcessor.Default, int excelVersion = 0)
    {
        fixed (char* name = locale)
        {
            Settings settings = new() { Size = (uint)sizeof(Settings), Date1904 = date1904 ? 1u : 0, Locale = name, Now = now?.ToOADate() ?? 0, Seed = seed, Processor = (uint)processor, ExcelVersion = (uint)excelVersion };
            int status = Native.dna_engine_new(&settings, out Handle);
            if (status == 2) throw new DnaCalcException($"This library cannot calculate as the processor {processor} and Excel version {(excelVersion == 0 ? "newest" : excelVersion)}");
            if (status != 0) throw new DnaCalcException($"The settings are not valid: {locale}");
        }
    }

    /// <summary>Whose last bits the answers have: never <see cref="DnaCalcProcessor.Default"/>.</summary>
    public DnaCalcProcessor Processor => (DnaCalcProcessor)Native.dna_processor(Handle);

    /// <summary>The version of Excel whose answers it gives, 2611 for one.</summary>
    public int ExcelVersion => (int)Native.dna_excel_version(Handle);

    /// <summary>Calls a worksheet function. An answer is a double, string, bool or <see cref="DnaCalcError"/>, or an object[,] of them.
    /// Arrays go in cells where a parameter takes only cells. An object[] given alone is the list of the arguments, as C# has it;
    /// to give it as one argument, write `(object)values`.</summary>
    public object Call(string function, params ReadOnlySpan<object?> arguments)
    {
        while (arguments.Length > 0 && arguments[^1] is DnaCalcMissing or System.Reflection.Missing) arguments = arguments[..^1];
        using Packed packed = new(arguments);
        Check(Native.dna_call(Handle, function, packed.Values, packed.Count, out Table* answer));
        return Single(answer);
    }

    public IReadOnlyList<DnaCalcFunctionInfo> List()
    {
        Check(Native.dna_functions(Handle, out Table* answer));
        return Rows(answer).Select(r => new DnaCalcFunctionInfo((string)r[0]!, (string)r[1]!, (string)r[2]!, Int(r[3]), Int(r[4]), (bool)r[5]!, (bool)r[6]!)).ToList();
    }

    public IReadOnlyList<DnaCalcParameterInfo> Parameters(string function)
    {
        Check(Native.dna_parameters(Handle, function, out Table* answer));
        return Rows(answer).Select(r => new DnaCalcParameterInfo((string)r[0]!, (bool)r[1]!, (bool)r[2]!, (bool)r[3]!)).ToList();
    }

    /// <summary>The handle of a thing of this engine, unless it or the engine is closed.</summary>
    internal nint Own(nint handle, string what) =>
        Handle == 0 ? throw new DnaCalcException("the engine is closed") : handle == 0 ? throw new DnaCalcException($"the {what} is closed") : handle;

    internal void Check(int status)
    {
        if (status == 4) throw new DnaCalcException("an engine works only on the thread that made it");
        if (status != 0) throw new DnaCalcException(new string(Native.dna_last_error(Handle)));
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

    /// <summary>Frees the engine with all that belongs to it. Refused, with everything left open, on another thread than the
    /// engine's and from a function that a calculation calls.</summary>
    public virtual void Dispose()
    {
        if (Handle != 0) Check(Native.dna_engine_free(Handle));
        Handle = 0;
        GC.SuppressFinalize(this);
    }
}
