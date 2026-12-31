from pathlib import Path
import dnacalc
for absolute in [False, True]:
    file = Path("Jan.xlsx")
    with dnacalc.Engine() as engine:
        book = engine.open_workbook(file.resolve() if absolute else file)
        print("absolute" if absolute else "relative", book["D2"], book["E2"])
        book.calculate(True)
        print("after full calculation", book["D2"], book["E2"])
        book.save("Jan-absolute.xlsx" if absolute else "Jan-relative.xlsx")
