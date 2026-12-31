from dnacalc import Engine
from dnacalc.functions import XLOOKUP

ids = [9007199254740992, 9007199254740993]
amounts = [125, 375]
for label, keys in [("number", ids), ("text", list(map(str, ids)))]:
    print(label, "Python", dict(zip(keys, amounts))[keys[1]])
    print("function", XLOOKUP(keys[1], keys, amounts))
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:A2"] = keys
        book["B1:B2"] = amounts
        book["C1"] = "=A1=A2"
        book["C2"] = "=XLOOKUP(A2,A1:A2,B1:B2)"
        print("cells", book["A1:C2"])
        book.save(label + ".xlsx")
    with Engine() as engine:
        print("reopened", engine.open_workbook(label + ".xlsx")["A1:C2"])
