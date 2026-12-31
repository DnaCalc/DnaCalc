from dnacalc import Engine
with Engine() as first, Engine() as second:
    north = first.new_workbook()
    south = second.new_workbook()
    north["A1:B2"] = [["North",1200],["Paid",150]]
    south["A1:B2"] = [["South",750],["Paid",200]]
    for book in (north,south):
        book["B3"] = "=B1-B2"
    app = north.application
    print(app.get("Range","A1").Value2)
    check = south.application
    print(check.get("Range","A1").Value2,app.get("Range","A1").Value2)
    app.get("Range","B2").Value2 = 350
    print(north["B3"],south["B3"])
