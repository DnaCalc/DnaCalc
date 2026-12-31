from dnacalc import Engine, ExcelError

for rule in ("copy","custom","prefix","cell","older","missing"):
    accepted = wrong = tries = 0
    with Engine() as engine:
        book = engine.open_workbook(rule+".xlsx")
        for product,limit in [("Milk",10),("Bread",12),("Tea",6),("Coffee",20)]:
            book["E1"] = product
            for amount in range(1,22):
                tries += 1
                try:
                    book.enter("E2",str(amount))
                    ok = True
                except ExcelError:
                    ok = False
                assert book["E3"] == limit
                assert ok == (amount <= (20 if rule in ("copy","custom") else 0 if rule == "missing" else limit))
                accepted += ok
                wrong += (ok != (amount <= limit))
                if ok:
                    assert book["E4"] == (amount <= limit)
                    assert book["E7"] == amount * 75
    print(rule, tries, accepted, wrong)
