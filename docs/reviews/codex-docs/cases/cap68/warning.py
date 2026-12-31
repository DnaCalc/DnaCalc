from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.open_workbook("base.xlsx")
    text = book.formula("E3")
    units = book.application.get("Range","E2")
    units.Validation.call("Add", 1, 1, 8, text)
    units.Validation.ShowError = True
    alert = units.FormatConditions.call("Add", 2, Missing, "=E2>" + text[1:])
    alert.Interior.Color = 255
    print(units.Validation.Formula1, alert.Formula1)
    for count in (6, 10):
        book.enter("E2", str(count))
        book.calculate(True)
        print(count, units.Validation.Value, units.DisplayFormat.Interior.Color, book["E7"])
        book.save(f"warning-{count}.xlsx")

for count in (6, 10):
    with Engine() as engine:
        book = engine.open_workbook(f"warning-{count}.xlsx")
        book.calculate(True)
        units = book.application.get("Range","E2")
        assert units.Validation.Value
        assert (units.DisplayFormat.Interior.Color == 255) == (count > 6)
        print(count, book["E4"], book["E7"])
