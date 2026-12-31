"""Start with order.xlsx. Vary which rule was created first."""
from dnacalc import Engine, Missing, ExcelError
from itertools import permutations
from collections import Counter

tests = {"B": "=B2>=5", "C": "=C2<7", "D": "=D2>C2"}
formats = {"B": '"Large "0', "C": '"Low "0', "D": '"WAIT"'}
for refresh in [False, True]:
    counts = Counter()
    for order in permutations("BCD"):
        for first, second in [("B", "C"), ("C", "B")]:
            with Engine() as engine:
                book = engine.open_workbook("order.xlsx")
                app = book.application

                def rules(col):
                    return app.get("Range", f"{col}2:{col}4").FormatConditions

                for col in "BCD":
                    rules(col).get("Item", 1).call("Delete")
                for col in order:
                    rule = rules(col).call("Add", 2, Missing, tests[col])
                    rule.NumberFormat = formats[col]
                a = rules(first).get("Item", 1)
                b = rules(second).get("Item", 1)
                assert a.Formula1 == tests[first] and b.Formula1 == tests[second]
                a.call("Delete")
                if refresh:
                    b = rules(second).get("Item", 1)
                try:
                    b.call("Delete")
                except ExcelError as error:
                    assert "1004" in str(error)
                    result = "refused"
                else:
                    book.calculate(True)
                    remaining = [c for c in "BCD" if rules(c).Count]
                    assert len(remaining) == 1
                    result = app.get("Range", "D2").DisplayFormat.NumberFormat
                    assert (result == formats["D"]) == (remaining == ["D"])
                counts[result] += 1
                print(refresh, "".join(order), first + second, result)
    print(counts)
