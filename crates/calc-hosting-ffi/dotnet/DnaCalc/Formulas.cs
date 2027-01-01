using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;

namespace DnaCalc;

/// <summary>A part of a formula and the value it gave; <see cref="DnaCalcMissing"/> when it was not needed.</summary>
public sealed record DnaCalcFormulaStep(string Text, object? Value, int Depth, int Start, int Length);
public sealed record DnaCalcFormulaProblem(string Message, int Start, int Length);
public sealed record DnaCalcCompletion(string Label, string Kind, string Description, int Start, int Length);
public sealed record DnaCalcCallInfo(string Name, string Signature, string Description, int Argument);

/// <summary>The functions, and formulas of them.</summary>
public unsafe class DnaCalcFormulas(string locale = "en-US", DateTime? now = null, ulong seed = 0, bool date1904 = false, DnaCalcProcessor processor = DnaCalcProcessor.Default, int excelVersion = 0)
    : DnaCalcFunctions(locale, now, seed, date1904, processor, excelVersion)
{
    readonly List<GCHandle> _defined = new();

    public DnaCalcFormula Formula(string text) => new(this, text);

    /// <summary>Makes a method or a lambda a worksheet function, by Excel-DNA's rules. A parameter's type converts what the
    /// cell holds, by Excel's rules and with the engine's locale for a text: double, int, long, decimal, bool, string, DateTime,
    /// double[], double[,]. A nullable type such as double? gets null for an empty cell. An object, object[] or object[,] parameter
    /// gets the values as they are. A value that does not convert, and an exception, give #VALUE!.</summary>
    public void Define(string name, Delegate function)
    {
        GCHandle held = GCHandle.Alloc(function);
        _defined.Add(held);
        Check(Native.dna_define(Handle, name, &Called, GCHandle.ToIntPtr(held)));
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvStdcall)])]
    static void Called(nint user, nint call, Value* arguments, uint count)
    {
        try
        {
            object? given = new Conversion(call).Invoke((Delegate)GCHandle.FromIntPtr(user).Target!, arguments, (int)count);
            using Packed answer = new([given], objectModel: false);
            if (answer.Values->Kind == Kind.Range) answer.Values->Kind = Kind.Array;
            Native.dna_answer(call, answer.Values);
        }
        catch { } // the cell gets #VALUE!
    }

    /// <summary>What the name at the caret can become.</summary>
    public IReadOnlyList<DnaCalcCompletion> Complete(string text, int caret)
    {
        Check(Native.dna_complete(Handle, text, (uint)caret, out Table* answer));
        return Rows(answer).Select(r => { var (start, length) = (Int(r[3]), Int(r[4])); return new DnaCalcCompletion((string)r[0]!, (string)r[1]!, (string)r[2]!, start, length); }).ToList();
    }

    /// <summary>The call around the caret, for a hint with its signature.</summary>
    public DnaCalcCallInfo? CallAt(string text, int caret)
    {
        Check(Native.dna_call_at(Handle, text, (uint)caret, out Table* answer));
        return Rows(answer).Select(r => new DnaCalcCallInfo((string)r[0]!, (string)r[1]!, (string)r[2]!, Int(r[3]))).FirstOrDefault();
    }

    public IReadOnlyList<(string Text, string Role)> Highlight(string text)
    {
        Check(Native.dna_highlight(Handle, text, out Table* answer));
        return Rows(answer).Select(r => { var (start, length) = (Int(r[0]), Int(r[1])); return (text.Substring(start, length), (string)r[2]!); }).ToList();
    }

    internal static IReadOnlyList<DnaCalcFormulaStep> Steps(string text, Table* answer) => Rows(answer).Select(r =>
    {
        var (start, length) = (Int(r[0]), Int(r[1]));
        return new DnaCalcFormulaStep(text.Substring(start, length).Trim(), r[3], Int(r[2]), start, length);
    }).ToList();

    public override void Dispose()
    {
        base.Dispose();
        foreach (GCHandle held in _defined) held.Free();
        _defined.Clear();
    }
}

/// <summary>A formula with the cells around it, on as many sheets as it names.</summary>
public sealed unsafe class DnaCalcFormula
{
    readonly DnaCalcFormulas _engine;
    readonly nint _made;
    nint _handle => _engine.Own(_made, "formula");
    string _text;

    internal DnaCalcFormula(DnaCalcFormulas engine, string text)
    {
        (_engine, _text) = (engine, text);
        engine.Check(Native.dna_formula_new(engine.Handle, text, out _made));
    }

    public string Text
    {
        get => _text;
        set { _engine.Check(Native.dna_formula_text(_handle, value)); _text = value; }
    }

    /// <summary>Gives cells their values: `formula["Rates!B2:B9"] = new double[] {...}`.</summary>
    public object? this[string address]
    {
        set { using Packed cells = new(value); _engine.Check(Native.dna_formula_set(_handle, address, cells.Values, cells.Count)); }
    }

    public void Name(string name, string meaning) => _engine.Check(Native.dna_formula_name(_handle, name, meaning));
    public void Place(string address) => _engine.Check(Native.dna_formula_place(_handle, address));

    public object? Value { get { _engine.Check(Native.dna_formula_value(_handle, out Table* t)); return DnaCalcFunctions.Single(t); } }

    /// <summary>The value as a cell shows it.</summary>
    public object? Shown(string format = "General") { _engine.Check(Native.dna_formula_shown(_handle, format, out Table* t)); return DnaCalcFunctions.Single(t); }

    /// <summary>What stops the formula; empty when it has a value.</summary>
    public IReadOnlyList<DnaCalcFormulaProblem> Problems
    {
        get
        {
            _engine.Check(Native.dna_formula_problems(_handle, out Table* t));
            return DnaCalcFunctions.Rows(t).Select(r => { var (start, length) = (DnaCalcFunctions.Int(r[0]), DnaCalcFunctions.Int(r[1])); return new DnaCalcFormulaProblem((string)r[2]!, start, length); }).ToList();
        }
    }

    public IReadOnlyList<DnaCalcFormulaStep> Steps { get { _engine.Check(Native.dna_formula_steps(_handle, out Table* t)); return DnaCalcFormulas.Steps(_text, t); } }

    /// <summary>The value of a part of the formula, as F9 gives it.</summary>
    public object? Part(string text)
    {
        int at = _text.IndexOf(text, StringComparison.Ordinal);
        if (at < 0) throw new ArgumentException($"{text} is no part of {_text}");
        _engine.Check(Native.dna_formula_part(_handle, (uint)at, (uint)text.Length, out Table* t));
        return DnaCalcFunctions.Single(t);
    }

    public IReadOnlyList<string> Reads { get { _engine.Check(Native.dna_formula_reads(_handle, out Table* t)); return DnaCalcFunctions.Rows(t).Select(r => (string)r[0]!).ToList(); } }
}
