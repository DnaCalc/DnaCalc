"""Join two parcels to their charges using a text label."""
from dnacalc import Engine

def register():
    engine = Engine()
    @engine.function
    def LABEL_FOR(code: str):
        return "Box-" + code
    return engine

def report(book):
    print(book["A2:C3"], "Second charge", book["B5"], book["C5"])

for name, first, as_text in [
    ("number", 1234567890123456, False),
    ("text", 1234567890123456, True),
    ("short", 123456789012346, False)
]:
    with register() as engine:
        book = engine.new_workbook()
        book["A1:C1"] = [["Parcel", "Label", "Charge"]]
        codes = [first, first + 1]
        book["A2:A3"] = list(map(str, codes)) if as_text else codes
        book["C2:C3"] = [85, 375]
        book["B2"] = "=LABEL_FOR(A2)"
        book["B3"] = "=LABEL_FOR(A3)"
        book["A5"] = "Second parcel"
        book["B5"] = "=XLOOKUP(B3,B2:B3,C2:C3)"
        book["C5"] = "=XLOOKUP(A3,A2:A3,C2:C3)"
        book.application.get("Range", "A1:C5").ColumnWidth = 27
        report(book)
        book.save(name + ".xlsx")
    with register() as engine:
        again = engine.open_workbook(name + ".xlsx")
        again.calculate(True)
        report(again)
