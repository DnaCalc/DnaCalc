from collections import Counter
from itertools import product
from dnacalc import Engine

counts = Counter()
for system, locale in product([False,True],["en-US","de-DE","fr-FR","en-ZA"]):
    with Engine(date_1904=system,locale=locale) as engine:
        book = engine.new_workbook()
        book.application.ActiveWorkbook.Date1904 = system
        assert book.application.ActiveWorkbook.Date1904 == system
        cells = lambda addr: book.application.get("Range",addr)
        target = cells("A1:A8")
        target.ColumnWidth = 26
        for hour, direction, visible, method in product([0,6,12,18,23],[-1,1],[False,True],["auto","days","series","linear"]):
            if direction < 0 and method == "linear":
                continue
            seed = "A1" if direction == 1 else "A8"
            start = engine.DATE(2026,12,7)
            target.call("ClearContents")
            target.NumberFormat = "dd mmm yyyy" + (" hh:mm" if visible else "")
            book[seed] = start + hour/24
            if method == "linear":
                target.call("DataSeries",2,3,1,1)
            else:
                cells(seed).call("AutoFill",target,{"days":5,"auto":0,"series":2}[method])
            book.calculate(True)
            values = book["A1:A8"][::direction]
            assert values[0][0] == start + hour/24
            for i,(received,) in enumerate(values[1:],1):
                date = start + direction*i
                if abs(received - (date+hour/24)) < 1e-9:
                    outcome = "kept" if hour else "midnight seed"
                elif received == date:
                    outcome = "lost"
                else:
                    raise ValueError((locale,system,hour,direction,visible,method,received,date))
                counts[method,visible,outcome] += 1
for k in sorted(counts):
    print(k,counts[k])
