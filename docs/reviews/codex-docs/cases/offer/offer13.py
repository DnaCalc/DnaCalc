import time
import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:A4"] = ["As of","Offer ends","Charge","Quantity"]
    book["B1"] = "=NOW()"
    book["B4"] = 1
    book["B3"] = "=IF(B1<=B2,50,75)*B4"
    book.calculate(True)
    start = book["B1"]
    book["B2"] = start + 1/86400
    def show(stage):
        print(stage, "seconds", round((book["B1"]-start)*86400,3), "charge",book["B3"])
    show("start")
    time.sleep(2)
    print("expired",engine.NOW()>book["B2"], engine.formula("=NOW()").value>book["B2"])
    book["B4"] = 2
    show("edit")
    book.application.call("CalculateFull")
    show("application")
    book.save("py-application.xlsx")
    book.calculate(True)
    show("workbook")
    book.save("py-workbook.xlsx")
