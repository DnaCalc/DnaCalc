from itertools import permutations
from collections import Counter
from debits import Engine, read

totals = Counter()
for amounts in permutations([120,430,750]):
    for mask in range(1,8):
        due = [bool(mask & (1<<i)) for i in range(3)]
        labels = ["North","East","West"]
        expect = [f"{x}, {y}" for x,y,show in zip(labels,amounts,due) if show]
        subtotal = sum(y for y,show in zip(amounts,due) if show)
        for mode in ("direct", "local"):
            with Engine() as engine:
                book = engine.open_workbook(mode + ".xlsx")
                sheet = book.application.ActiveWorkbook.Worksheets.get("Item","Charges")
                book["Charges!B2:B4"] = list(amounts)
                book["Charges!C2:C4"] = ["Due" if show else "Paid" for show in due]
                sheet.get("Range","A1:C4").call("AutoFilter",3,"Due")
                book.calculate(True)
                live = read(book)
                book.save("subset.xlsx")
            with Engine() as engine:
                book = engine.open_workbook("subset.xlsx")
                book.calculate(True)
                saved = read(book)
                assert live == saved and live[-1] == subtotal
                shown = saved[3]
                mismatches = sum(a != b for a,b in zip(shown,expect,strict=True))
                totals[mode, "wrong charts"] += int(mismatches>0)
                totals[mode, "wrong labels"] += mismatches
                totals[mode, "charts"] += 1
                totals[mode, "labels"] += len(shown)
                print(amounts,mask,mode,expect,shown,subtotal)
for key in sorted(totals):
    print(*key,totals[key])
