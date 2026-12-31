import dnacalc

for tag,settings in [("default",{}),("seven",{"seed":7}),("eight",{"seed":8})]:
    with dnacalc.Engine(**settings) as engine:
        book = engine.new_workbook()
        book["A1:B1"] = [["Invoices",1000]]
        book["A2:D2"] = [["Evaluate","Function","Formula","Cell"]]
        text = "=RANDBETWEEN(1,B1)"
        app = book.application
        test = engine.formula(text)
        test["B1"] = 1000
        book["E1"] = text
        rows = []
        for i in range(20):
            book.calculate(True)
            rows.append([app.call("Evaluate",text),engine.RANDBETWEEN(1,1000),test.value,book["E1"]])
        book["A3:D22"] = rows
        for c in "ABCD":
            book[c+"23"] = f"=ROWS(UNIQUE({c}3:{c}22))"
        print(tag,rows[0],book["A23:D23"])
        book.save("py-"+tag+".xlsx")
