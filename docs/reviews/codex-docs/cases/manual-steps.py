import dnacalc
engine = dnacalc.Engine()
book = engine.open_workbook("manual.xlsx")
book["B3"] = 0.115
print("B4 before steps", round(book["B4"], 2))
for step in book.steps("B4"):
    print("  " * step.depth + step.text, "=", round(step.value, 4))
print("B4 after steps", round(book["B4"], 2))
book.save("new.xlsx")
print("B4 after save", round(book["B4"], 2))
engine.close()
engine = dnacalc.Engine()
print("B4 reopened", round(engine.open_workbook("new.xlsx")["B4"], 2))
engine.close()
