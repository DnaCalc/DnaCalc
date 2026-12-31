from dnacalc import Engine
with Engine() as engine:
    codes = [101,102]
    prices = [[150,75],[400,200]]
    print(engine.ROWS(codes),engine.COLUMNS(codes))
    for code in codes:
        print(code, engine.XLOOKUP(code,codes,prices))
