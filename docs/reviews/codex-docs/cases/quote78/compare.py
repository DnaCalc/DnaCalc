"""Compare the published loan for the same score in a cell and in a Data Table."""
from dnacalc import Engine, Missing

def register(engine):
    calls = []

    @engine.function
    def RATE_FOR(score: float):
        calls.append(score)
        return 0.0925 if score >= 700 else 0.115

    return calls

def prepare(book, rate):
    book["A1:B3"] = [["Amount", 250000], ["Months", 240], ["Score", 712]]
    book["A4:A5"] = ["Rate", "Payment"]
    book["B4"] = rate
    book["B5"] = "=PMT(B4/12,B2,-B1)"
    book["D1:G1"] = [["Score", "Rate", "Table", "Per row"]]
    book["D3:D5"] = [640, 700, 712]
    book["E2"] = "=B4"
    book["F2"] = "=B5"
    app = book.application
    def cells(address):
        return app.get("Range", address)
    cells("A1:G5").ColumnWidth = 13
    cells("C1").ColumnWidth = 2
    cells("B4").NumberFormat = cells("E2:E5").NumberFormat = "0.00%"
    cells("B5").NumberFormat = cells("F2:G5").NumberFormat = "#,##0.00"
    book.calculate(True)
    assert cells("D2:F5").call("Table", Missing, cells("B3"))
    book.calculate(True)

def check(book):
    print("Current", book["B3:B5"])
    print("Trials", book["D3:G5"])

if __name__ == "__main__":
    for label, rate in [("loan", "=IFERROR(RATE_FOR(B3),0.115)"),
                        ("direct", "=RATE_FOR(B3)"),
                        ("plain", "=IF(B3>=700,0.0925,0.115)")]:
        with Engine() as engine:
            calls = register(engine)
            book = engine.new_workbook()
            prepare(book, rate)
            print(label, "scores received before row checks", calls)
            for row in (3, 4, 5):
                trial = rate[1:].replace("B3", f"D{row}")
                book[f"G{row}"] = f"=PMT({trial}/12,$B$2,-$B$1)"
            book.calculate(True)
            check(book)
            book.save(label + ".xlsx")

        with Engine() as engine:
            register(engine)
            book = engine.open_workbook(label + ".xlsx")
            book.calculate(True)
            check(book)
            book.save("py-" + label + ".xlsx")
            for score in (640, 700, 712):
                book["B3"] = score
                book.calculate(True)
                print("Entered", score, book["B4"], book["B5"])
