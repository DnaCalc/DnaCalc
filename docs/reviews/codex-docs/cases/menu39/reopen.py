from dnacalc import Engine

for row in (False, True):
    with Engine() as engine:
        @engine.function
        def FLAT_CODES(n):
            return [[101, 102]] if row else [101, 102]
        @engine.function
        def OBJ_CODES(n):
            return [[101, 102]] if row else [101, 102]
        @engine.function
        def COL_CODES(n):
            return [[101], [102]]
        b = engine.open_workbook("vectors.xlsx")
        b.calculate(True)
        print("row" if row else "flat", b["A5:B6"], [b[c+str(i)] for i in (5, 8, 11, 14, 17) for c in "EG"])
        b.save("py-row.xlsx" if row else "py-flat.xlsx")
