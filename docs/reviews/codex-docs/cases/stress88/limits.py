from dnacalc import Engine, Missing
from collections import Counter
from itertools import product

results = Counter()
with Engine() as engine:
    book = engine.new_workbook()
    cells = book.application.get("Range","A1:A43")
    for base,increment,steps in product([500,700,800,850,900,925,975,1100,1250,1500],
                                       [5,10,20,25,50,75,100], [1,2,3,4,5,9,10,12,20,40]):
        target = base + increment*steps
        for scale in [10000,1]:
            cells.call("ClearContents")
            book["A1"] = base/scale
            cells.call("DataSeries",2,-4132,Missing,increment/scale,target/scale)
            filled = [round(v*scale,7) for v, in book["A1:A43"] if v is not None]
            expected = list(range(base,target+1,increment))
            if filled == expected:
                results[scale,"complete"] += 1
            elif filled == expected[:-1]:
                results[scale,"short"] += 1
            else:
                raise ValueError((base,increment,steps,scale,filled,expected))
print(results)
