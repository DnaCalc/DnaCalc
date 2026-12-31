from dnacalc import Engine

for separate in (False, True):
    for read_old in (False, True):
        with Engine() as first, Engine() as second:
            north = first.new_workbook()
            south = (second if separate else first).new_workbook()
            north["B2:B3"] = [100, 200]
            south["B2:B3"] = [400, 500]
            south["D2:D3"] = [120, 240]
            a, b = north.application, south.application
            x = a.get("Range", "B2:B3")
            if read_old:
                print("Past", b.get("Range", "D2:D3").Value2)
            y = b.get("Range", "B2:B3")
            fn = b.WorksheetFunction
            print(separate, read_old, x.Value2, y.Value2)
            print(fn.call("Sum", x, y), fn.call("Sum", y, x),
                  fn.call("Sum", x.Value2, y.Value2))
