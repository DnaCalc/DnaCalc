"""Compare 100 parcel labels at each length with the local Python wheel."""
from dnacalc import Engine

def register():
    engine = Engine()

    @engine.function
    def LABEL_FOR(code: str):
        return "Box-" + code

    @engine.function
    def WHOLE_LABEL(code: int):
        return "Box-" + str(code)

    return engine

def audit(book):
    for group in range(4):
        first = group * 100 + 1
        cells = book[f"A{first}:C{first + 99}"]
        base = 10 ** (12 + group)
        for offset, (number, label, whole) in enumerate(cells):
            assert number == base + offset
            assert label == "Box-" + format(number, ".15g")
            assert whole == "Box-" + str(base + offset)
        print(group + 13, "digits, distinct numbers and labels", [len(set(col)) for col in zip(*cells)])

with register() as engine:
    book = engine.new_workbook()
    book["A1:A400"] = [10 ** power + n for power in range(12, 16) for n in range(100)]
    for row in range(1, 401):
        book[f"B{row}"] = f"=LABEL_FOR(A{row})"
        book[f"C{row}"] = f"=WHOLE_LABEL(A{row})"
    audit(book)
    book.save("batch.xlsx")

with register() as engine:
    again = engine.open_workbook("batch.xlsx")
    again.calculate(True)
    audit(again)
