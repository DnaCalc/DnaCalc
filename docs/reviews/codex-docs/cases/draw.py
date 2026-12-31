import dnacalc

def fresh():
    return dnacalc.Engine(seed=7, processor="amd")

engine = fresh()
book = engine.new_workbook()
book["A1"] = "=RAND()"
book.save("draw.xlsx")
engine.close()

for read_first in [False, True]:
    for route in ["workbook", "application"]:
        engine = fresh()
        book = engine.open_workbook("draw.xlsx")
        if read_first:
            print("initial", book["A1"])
        draws = []
        for i in range(2):
            if route == "workbook":
                book.calculate(True)
            else:
                book.application.call("CalculateFull")
            draws.append(book["A1"])
        print(read_first, route, draws)
        engine.close()
