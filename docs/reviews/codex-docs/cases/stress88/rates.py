from dnacalc import Engine, Missing

for name in ["stop","length","below","above"]:
    with Engine() as engine:
        book = engine.open_workbook("loan.xlsx")
        target = book.application.get("Range","A9:A18")
        stop = {"stop":0.115, "length":Missing, "below":0.1149, "above":0.1151}[name]
        target.call("DataSeries",2,-4132,Missing,0.0025,stop)
        book.calculate(True)
        print(name,book["A17:B18"],book["B20:B22"])
        book.save("py-"+name+".xlsx")
