"""One formula, looked into: its value, its steps, what is wrong with it, and help while it is typed. The same as
explain.c and Explain/Program.cs."""
from dnacalc.formulas import Formulas, Missing

with Formulas() as excel:
    tax = excel.formula("=IF(B1>Limit, (B1-Limit)*Rate, 0)")
    tax["B1"] = 520_000
    tax["Rates!A1:B2"] = [["Limit", 370_500], ["Rate", 0.31]]
    tax.name("Limit", "=Rates!$B$1")
    tax.name("Rate", "=Rates!$B$2")

    print(tax.text, "is", tax.value, "shown as", tax.shown("#,##0.00"))
    for step in tax.steps:
        print("  " * (step.depth + 1) + step.text, "=", "not needed" if step.value is Missing else step.value)
    print("F9 on B1-Limit:", tax.part("B1-Limit"))
    print("it read:", ", ".join(tax.reads))

    tax.text = "=SUM(B1, , (2)"
    for problem in tax.problems:
        print(f"at {problem.start}: {problem.message}")

    for one in excel.complete("=XLO", 4):
        print(f"{one.label}: {one.description}")
    call = excel.call_at("=XLOOKUP(A1, B1:B9, ", 20)
    print(f"{call.signature}, argument {call.argument + 1}")
