using System;
using System.Collections.Generic;

[assembly: System.Runtime.CompilerServices.InternalsVisibleTo("DnaCalc.Excel")]

namespace DnaCalc;

public enum DnaCalcMacroLevel { Off, Guarded, Unguarded }

/// <summary>One application: its settings, its functions and its open workbooks.</summary>
public unsafe class DnaCalcEngine : DnaCalcFormulas
{
    public DnaCalcEngine(string locale = "en-US", DateTime? now = null, ulong seed = 0, DnaCalcMacroLevel macros = DnaCalcMacroLevel.Off, DnaCalcProcessor processor = DnaCalcProcessor.Default, int excelVersion = 0)
        : base(locale, now, seed, processor: processor, excelVersion: excelVersion)
    {
        if (macros != DnaCalcMacroLevel.Off) Check(Native.dna_allow_macros(Handle, (uint)macros));
    }

    /// <summary>The open workbooks.</summary>
    internal readonly HashSet<nint> Books = new();

    public DnaCalcWorkbook NewWorkbook() { Check(Native.dna_workbook_new(Handle, out nint book)); return new(this, book); }
    public DnaCalcWorkbook OpenWorkbook(string path) { Check(Native.dna_workbook_open(Handle, path, out nint book)); return new(this, book); }
}

/// <summary>A workbook. Reading calculates; a string that starts with "=" is written as a formula.</summary>
public sealed unsafe class DnaCalcWorkbook
{
    readonly DnaCalcEngine _engine;
    nint _handle;
    internal nint Handle => _engine.Own(_handle, "workbook");

    internal DnaCalcWorkbook(DnaCalcEngine engine, nint handle)
    {
        (_engine, _handle) = (engine, handle);
        engine.Books.Add(handle);
    }

    // The workbook that takes a call on an object: this one, or when it is closed any other of the engine, for an object such as
    // Application outlives it.
    nint Through()
    {
        if (_handle == 0 && _engine.Handle != 0)
            foreach (nint other in _engine.Books) return other;
        return Handle;
    }

    [System.Diagnostics.CodeAnalysis.AllowNull]
    public object this[string address]
    {
        get { _engine.Check(Native.dna_get(Handle, address, out Table* t)); return DnaCalcFunctions.Single(t); }
        set
        {
            if (value is string text && text.StartsWith('=')) { Enter(address, text); return; }
            using Packed cells = new(value);
            _engine.Check(Native.dna_set(Handle, address, cells.Values, cells.Count));
        }
    }

    /// <summary>Types a text into a cell, as a person does: "24 Dec" becomes a date.</summary>
    public void Enter(string address, string text) => _engine.Check(Native.dna_enter(Handle, address, text));
    /// <summary>Why DNA Calc has no value for a cell that gives <see cref="DnaCalcUnsupported"/>.</summary>
    public object? Why(string address) { _engine.Check(Native.dna_why(Handle, address, out Table* t)); return DnaCalcFunctions.Single(t); }
    public void Calculate(bool everything = false) => _engine.Check(Native.dna_calculate(Handle, everything ? 1 : 0));
    public string Formula(string cell) { _engine.Check(Native.dna_workbook_formula(Handle, cell, out Table* t)); return (string)DnaCalcFunctions.Single(t)!; }
    /// <summary>How the formula in a cell came to its value, part by part.</summary>
    public IReadOnlyList<DnaCalcFormulaStep> Steps(string cell) { string text = Formula(cell); _engine.Check(Native.dna_workbook_steps(Handle, cell, out Table* t)); return DnaCalcFormulas.Steps(text, t); }
    /// <summary>Saves the workbook as this file, which is its file from then on, as Excel's Save As does.</summary>
    public void Save(string path) => _engine.Check(Native.dna_workbook_save(Handle, path));
    /// <summary>Closes the workbook without saving it. Closing the engine closes all of its workbooks. Refused, with the workbook
    /// left open, on another thread than the engine's and from a function that this workbook's calculation calls.</summary>
    public void Close()
    {
        if (_engine.Handle != 0 && _handle != 0) _engine.Check(Native.dna_workbook_close(_handle));
        _engine.Books.Remove(_handle);
        _handle = 0;
    }

    /// <summary>A member of Excel's object model by its name; object 0 is Application. The classes of
    /// Microsoft.Office.Interop.Excel in DnaCalc.Excel are made of this call.</summary>
    internal object? Member(ulong target, string member, int how, ReadOnlySpan<object?> arguments)
    {
        using Packed packed = new(arguments, objectModel: true);
        _engine.Check(Native.dna_member(Through(), target, member, how, packed.Values, packed.Count, out Table* t));
        return DnaCalcFunctions.Single(t);
    }

    internal string Class(ulong target) { _engine.Check(Native.dna_class(Through(), target, out Table* t)); return (string)DnaCalcFunctions.Single(t)!; }
    internal void Release(ulong target) { if (_engine.Handle != 0 && _engine.Books.Count > 0) Native.dna_release(Through(), target); }
}
