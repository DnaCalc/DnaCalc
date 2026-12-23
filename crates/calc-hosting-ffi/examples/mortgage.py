"""Excel's functions alone: a mortgage, and a price list looked up. The same as mortgage.c and Mortgage/Program.cs."""
from dnacalc.functions import COUNTIF, PMT, TEXT, XLOOKUP

print("payment:", round(PMT(0.0925 / 12, 240, -250_000), 2))

# An array of rates gives an array of payments, as in a formula.
payments = PMT([[0.08 / 12, 0.09 / 12, 0.10 / 12]], 240, -250_000)
print("at 8%, 9%, 10%:", *(round(one, 2) for one in payments[0]))

# Lists, NumPy arrays and data frame columns are arrays too. COUNTIF takes only cells, so its list goes in cells.
items, prices = ["bread", "milk", "rice"], [18.5, 21.99, 34]
print("milk:", XLOOKUP("MILK", items, prices))
print("over 20:", COUNTIF(prices, ">20"))
print("no such item:", XLOOKUP("tea", items, prices))
print("in words:", TEXT(46380, "dddd d mmmm yyyy"))
