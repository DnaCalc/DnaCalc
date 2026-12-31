from itertools import product
from sales import create, series, Engine, ExcelError


def check(i, kind, labels, n, route, change):
    file = f"test{i}.xlsx"
    with Engine() as engine:
        if route == "opened":
            create(engine, kind, labels).save("start.xlsx")
    with Engine() as engine:
        book = (engine.open_workbook("start.xlsx") if route == "opened"
                else create(engine, kind, labels))
        before = series(book, n)
        assert (before.AxisGroup, before.ChartType) == (1, kind)
        error = "ok"
        try:
            if change == "axis":
                before.AxisGroup = 2
            elif change == "type":
                before.ChartType = 51 if kind == 4 else 4
            elif change == "invalid":
                before.AxisGroup = 3
            elif change == "same":
                before.AxisGroup = 1
        except ExcelError as why:
            error = str(why)
        after = series(book, n)
        read = (after.AxisGroup, after.ChartType)
        book.save(file)
    with Engine() as engine:
        book = engine.open_workbook(file)
        saved = series(book, n)
        assert (saved.AxisGroup, saved.ChartType) == read
        assert saved.Name == ("Target" if n == 1 else "Sales")
        print(i, kind, labels, n, route, change, *read, error)


for i, settings in enumerate(product((51, 4), (False, True), (1, 2),
                                     ("new", "opened"), ("same", "axis", "type", "invalid"))):
    check(i, *settings)
