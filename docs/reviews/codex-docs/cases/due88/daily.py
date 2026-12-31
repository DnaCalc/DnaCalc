from dnacalc import Engine

for base in ["due","time"]:
    for method in ["days","auto","series","linear"]:
        with Engine() as engine:
            book = engine.open_workbook(base+".xlsx")
            cells = lambda addr: book.application.get("Range", addr)
            source = cells("A2")
            target = cells("A2:A5")
            if method == "linear":
                target.call("DataSeries",2,3,1,1)
            else:
                source.call("AutoFill",target,{"days":5,"auto":0,"series":2}[method])
            book.calculate(True)
            print(base,method,book["A2:A5"],book["C7"])
            book.save(f"py-{base}-{method}.xlsx")
