import dnacalc

with dnacalc.Engine() as engine:
    quarters = engine.formula("=Q1+Q2", Q1=125, Q2=375)
    names = engine.formula("=sales_Q1+sales_Q2", sales_Q1=125, sales_Q2=375)
    cells = engine.formula("=Q1+Q2")
    cells["Q1:Q2"] = [125, 375]
    for case in (quarters, names, cells):
        print(case.value, case.reads, case.problems)
