from dnacalc import Engine
from itertools import product
from collections import Counter

counts = Counter()
for form, layout, changed in product(["=B2:B4*1", "=SORT(B2:B4)", "=FILTER(B2:B4,A2:A4<>0)", "=XLOOKUP(A2:A4,A2:A4,B2:B4)"],["cell","index","single"],range(2,5)):
    with Engine() as e:
        b = e.new_workbook()
        b["A2:B4"] = [["Milk",100],["Bread",200],["Tea",300]]
        if layout != "single":
            b["D2"] = form
        for n in range(2,5):
            if layout == "single":
                b[f"D{n}"] = f"=XLOOKUP(A{n},A2:A4,B2:B4)"
            value = f"INDEX(D2#,{n-1})" if layout == "index" else f"D{n}"
            b[f"E{n}"] = "=2*"+value
            b[f"F{n}"] = f"=E{n}+10"
        b.calculate(True)
        price = f"B{changed}"
        total = f"F{changed}"
        before = b[total]
        b[price] = b[price]+50
        b.calculate(True)
        assert b[total] == before + 100
        app = b.application
        p = app.get("Range",price)
        t = app.get("Range",total)
        forward = app.call("Intersect",p.Dependents,t) is not None
        backward = app.call("Intersect",t.Precedents,p) is not None
        print(form,layout,price,total,forward,backward)
        counts[layout,forward,backward] += 1
print(counts)
