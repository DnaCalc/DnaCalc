from dnacalc.functions import COUNTIF, PMT

for rates in [[0.08, 0.09, 0.10], [0.09, 0.10], [0.10]]:
    payments = PMT([[rate / 12 for rate in rates]], 240, -250_000)
    print("rates", rates, "returned", payments)
    try:
        print("payments:", *(round(one, 2) for one in payments[0]))
    except TypeError as error:
        print("cannot print:", error)
    print("over 2300:", COUNTIF(payments, ">2300"))
    rows = payments if isinstance(payments, list) else [[payments]]
    print("kept as a row:", *(round(one, 2) for one in rows[0]))
    print("over 2300:", COUNTIF(rows, ">2300"))
