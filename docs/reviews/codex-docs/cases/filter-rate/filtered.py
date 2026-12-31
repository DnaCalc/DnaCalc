import dnacalc


def register(engine):
    @engine.function
    def RATE_FOR(score: float):
        return 0.0925 if score >= 700 else 0.115


def check(book):
    book.calculate(True)
    for row in range(2, 5):
        print(book[f"D{row}:I{row}"][0])


with dnacalc.Engine() as engine:
    register(engine)
    book = engine.new_workbook()
    book["A1:B4"] = [["Code", "Score"], ["Red", 640], ["Blue", 712], ["Green", 715]]
    book["D1:I1"] = [["Code", "Selected", "Inline rate", "Inline bill", "Via E", "Via INDEX"]]
    book["D2:D4"] = ["Blue", "Red", "Green"]
    for row in range(2, 5):
        selected = f"FILTER(B$2:B$4,A$2:A$4=D{row})"
        book[f"E{row}"] = "=" + selected
        book[f"F{row}"] = f"=RATE_FOR({selected})"
        book[f"G{row}"] = f"=PMT(IFERROR(F{row},0.115)/12,240,-250000)"
        book[f"H{row}"] = f"=PMT(RATE_FOR(E{row})/12,240,-250000)"
        book[f"I{row}"] = f"=PMT(RATE_FOR(INDEX({selected},1))/12,240,-250000)"
    book.application.get("Range", "D1:I4").ColumnWidth = 16
    book.application.get("Range", "G2:I4").NumberFormat = "#,##0.00"
    check(book)
    print(engine.failure)
    book.save("filtered.xlsx")

with dnacalc.Engine() as engine:
    register(engine)
    check(engine.open_workbook("filtered.xlsx"))
