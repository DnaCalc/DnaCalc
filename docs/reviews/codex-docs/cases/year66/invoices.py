"""Run in a fresh folder with dnacalc 0.3.1 installed."""
from datetime import datetime
from dnacalc import Engine

def statement(engine, suffix, prefix):
    b = engine.new_workbook()
    codes = [prefix + "12-24", prefix + "12-24-" + suffix]
    b["A1:F1"] = [["Account", "Charge", "Bill", "Check", "Entries", "Text?"]]
    b.application.get("Range", "A2:A3").NumberFormat = "@"
    b["A2:A3"] = codes
    b["B2:B3"] = [750, 250]
    for row in ("2", "3"):
        b["C"+row] = "=SUMIF(A$2:A$3,A"+row+",B$2:B$3)"
        b["D"+row] = "=SUM(FILTER(B$2:B$3,A$2:A$3=A"+row+"))"
        b["E"+row] = "=COUNTIF(A$2:A$3,A"+row+")"
        b["F"+row] = "=ISTEXT(A"+row+")"
    b["A4"] = "Totals"
    for col in "BCD":
        b[col+"4"] = f"=SUM({col}2:{col}3)"
    b["A5"] = "Same code?"
    b["B5"] = "=A2=A3"
    b.application.get("Range", "A1:F1").ColumnWidth = 13
    b.save("input.xlsx")
    b.close()

def inspect(e, b):
    b.calculate(True)
    codes = [b["A2"], b["A3"]]
    print(b["A2:F5"])
    print("dates", [e.DATEVALUE(code) for code in codes])
    print("direct", [e.SUMIF(codes, key, [750, 250]) for key in codes])
    print("lookup", [e.XLOOKUP(key, codes, [750, 250]) for key in codes])
    print("steps", [next(x.value for x in b.steps(k) if x.depth == 0)
                    for k in ("C2","C3","C4")])
    f = e.formula("=SUMIFS(B2:B3,A2:A3,A2)")
    f["A2:A3"] = codes
    f["B2:B3"] = [750, 250]
    print("preview", f.problems, f.value)

for name, suffix, prefix in [("batch", "27", ""), ("prior", "26", ""), ("tag", "27", "R-")]:
    with Engine(now=datetime(2026,12,31,12), processor="amd") as e:
        statement(e, suffix, prefix)
    for year, month, day in [(2026,12,31),(2027,1,1),(2028,1,1)]:
        with Engine(now=datetime(year,month,day,12), processor="amd") as e:
            print(name,year)
            b = e.open_workbook("input.xlsx")
            inspect(e, b)
            b.save(f"{name}{year}.xlsx")
