// An Excel-DNA add-in with a task pane that is a form of CalcForms: it writes orders to the sheet. The same source
// runs in Excel and in DNA Calc.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using DnaCalc.Forms;
using ExcelDna.Integration;

public static class Commands
{
    static OrderPane s_pane;

    [ExcelCommand(Name = "ORDER.PANE", MenuName = "Orders", MenuText = "Order pane")]
    public static void ShowOrderPane() => (s_pane ??= new OrderPane()).Show();
}

public sealed class OrderPane : FormPane
{
    static readonly string[] s_units = { "Box", "Each", "Pallet" };
    readonly List<string[]> _orders = new List<string[]>();
    string _customer = "Contoso", _quantity = "120", _said = "";
    int _unit, _chosen = -1;
    bool _rush;

    public OrderPane() : base("Orders", "Orders") { }

    protected override void Draw(FormDrawing form)
    {
        bool complete = _customer.Trim() != "" && double.TryParse(_quantity, NumberStyles.Any, CultureInfo.CurrentCulture, out _);
        double left = 8, wide = Math.Max(120, form.Width - 16), half = (wide - 8) / 2;
        form.Height = Math.Max(230, form.Height);
        form.Label("customer label", "Customer", left, 8, wide, 12);
        form.Field("customer", _customer, left, 21, wide, 17);
        form.Label("quantity label", "Quantity", left, 44, half, 12);
        form.Field("quantity", _quantity, left, 57, half, 17);
        form.Label("unit label", "Unit", left + half + 8, 44, half, 12);
        form.Drop("unit", s_units, _unit, left + half + 8, 57, half, 17);
        form.Check("rush", "Rush order", _rush, left, 81, wide, 15);
        form.Button("save", "Save order", left, 102, 70, 20, isDefault: true, enabled: complete);
        form.Label("said", complete ? _said : "Give a customer and a number.", left + 78, 106, wide - 78, 12, bold: true);
        form.List("orders", new[] { wide * 0.5, wide * 0.25, wide * 0.2 }, _orders, _chosen, left, 130, wide, form.Height - 138);
    }

    protected override void Happened(FormEvent what)
    {
        switch (what.Id)
        {
            case "customer": _customer = what.Text; break;
            case "quantity": _quantity = what.Text; break;
            case "unit": _unit = what.Row; break;
            case "rush": _rush = what.On; break;
            case "orders": _chosen = what.Row; break;
            case "save": InCommand(Save); break;
        }
    }

    void Save()
    {
        double quantity = double.Parse(_quantity, NumberStyles.Any, CultureInfo.CurrentCulture);
        var row = new object[,] { { _customer, quantity, s_units[_unit], _rush ? "Rush" : "" } };
        int at = _orders.Count + 1;
        if (at == 1) new ExcelReference(0, 0, 0, 3).SetValue(new object[,] { { "Customer", "Quantity", "Unit", "Rush" } });
        new ExcelReference(at, at, 0, 3).SetValue(row);
        _orders.Add(new[] { _customer, _quantity, s_units[_unit] });
        _chosen = _orders.Count - 1;
        _said = "Order " + at + " saved";
    }
}
