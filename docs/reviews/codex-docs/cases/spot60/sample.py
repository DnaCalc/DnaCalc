from dnacalc import Engine

for seed in (0, 1, 7):
    with Engine(seed=seed, processor="amd", now=46380, excel_version=2611) as engine:
        sample = engine.formula("=RANDBETWEEN(1,1000)")
        book = engine.new_workbook()
        book["A1:C1"] = [["Sample seed", "Call", "Formula"]]
        rows = [[seed, engine.RANDBETWEEN(1, 1000), sample.value] for _ in range(6)]
        book["A2:C7"] = rows
        print(seed, book["B2:C7"])
        book.save(f"py-{seed}.xlsx")
