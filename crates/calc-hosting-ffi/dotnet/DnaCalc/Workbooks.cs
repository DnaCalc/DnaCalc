using System;
using System.Collections.Generic;

[assembly: System.Runtime.CompilerServices.InternalsVisibleTo("DnaCalc.Excel")]

namespace DnaCalc;

public enum Macros { Off, Guarded, Unguarded }

/// <summary>One application: its settings, its functions and its open workbooks.</summary>
public unsafe class Engine : Formulas
{
    public Engine(string locale = "en-US", DateTime? now = null, ulong seed = 0, Macros macros = Macros.Off) : base(locale, now, seed)
    {
        if (macros != Macros.Off) Check(Native.dna_allow_macros(Handle, (uint)macros));
    }

    public Book New() { Check(Native.dna_book_new(Handle, out nint book)); return new(this, book); }
    public Book Open(string path) { Check(Native.dna_book_open(Handle, path, out nint book)); return new(this, book); }
}

/// <summary>A workbook. Reading calculates; a string that starts with "=" is written as a formula.</summary>
public sealed unsafe class Book
{
    internal readonly Engine Engine;
    internal readonly nint Handle;

    internal Book(Engine engine, nint handle) => (Engine, Handle) = (engine, handle);

    [System.Diagnostics.CodeAnalysis.AllowNull]
    public object this[string address]
    {
        get { Engine.Check(Native.dna_get(Handle, address, out Table* t)); return Functions.Single(t); }
        set
        {
            if (value is string text && text.StartsWith('=')) { Enter(address, text); return; }
            using Packed cells = new(value);
            Engine.Check(Native.dna_set(Handle, address, cells.Values, cells.Count));
        }
    }

    /// <summary>Types a text into a cell, as a person does: "24 Dec" becomes a date.</summary>
    public void Enter(string address, string text) => Engine.Check(Native.dna_enter(Handle, address, text));
    public void Calculate(bool everything = false) => Engine.Check(Native.dna_calculate(Handle, everything ? 1 : 0));
    public string Formula(string cell) { Engine.Check(Native.dna_book_formula(Handle, cell, out Table* t)); return (string)Functions.Single(t)!; }
    /// <summary>How the formula in a cell came to its value, part by part.</summary>
    public IReadOnlyList<Step> Steps(string cell) { string text = Formula(cell); Engine.Check(Native.dna_book_steps(Handle, cell, out Table* t)); return Formulas.Steps(text, t); }
    public void Save(string path) => Engine.Check(Native.dna_book_save(Handle, path));
    public void Close() => Native.dna_book_close(Handle);

    /// <summary>A member of Excel's object model by its name; object 0 is Application. The classes of
    /// Microsoft.Office.Interop.Excel in DnaCalc.Excel are made of this call.</summary>
    internal object? Member(ulong target, string member, int how, ReadOnlySpan<object?> arguments)
    {
        using Packed packed = new(arguments, objectModel: true);
        Engine.Check(Native.dna_member(Handle, target, member, how, packed.Values, packed.Count, out Table* t));
        return Functions.Single(t);
    }

    internal string Class(ulong target) { Engine.Check(Native.dna_class(Handle, target, out Table* t)); return (string)Functions.Single(t)!; }
    internal void Release(ulong target) => Native.dna_release(Handle, target);
}
