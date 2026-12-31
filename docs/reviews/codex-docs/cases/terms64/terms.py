import dnacalc
from dnacalc.functions import PMT, COUNTIF

rates = [[0.08, 0.09, 0.10]]
terms = [120, 240]
text = "=PMT(rate/12, months, -amount)"
with dnacalc.Engine() as engine:
    payment = engine.formula(text, rate=0.0925, months=240, amount=250_000)
    print(payment.shown("#,##0.00"))
    for rate, months in [(rates, 240), (0.09, terms)]:
        try:
            print(engine.formula(text, rate=rate, months=months, amount=250_000).value)
        except dnacalc.ExcelError as error:
            print(error)

    offers = engine.formula(text, amount=250_000)
    offers["B1:D1"] = rates
    offers["A2:A3"] = terms
    offers.name("rate", "=Sheet1!$B$1:$D$1")
    offers.name("months", "=Sheet1!$A$2:$A$3")
    print(offers.shown("#,##0.00"))
    direct = PMT([[r / 12 for r in rates[0]]], terms, -250_000)
    assert offers.problems == [] and direct == offers.value
    print("At most 2300:", COUNTIF(direct, "<=2300"))
