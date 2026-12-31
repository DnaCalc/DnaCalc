import datetime
import dnacalc

def day(n):
    return datetime.datetime(2026,12,n,10,0)

with dnacalc.Engine(now=day(23)) as engine:
    bill = engine.new_workbook()
    bill["A1:B3"] = [["Today",None],["Due",day(24).date()],["Due now",None]]
    bill["B1"] = "=TODAY()"
    bill["B3"] = "=IF(B1>=B2,750,0)"
    bill.application.get("Range","B1:B2").NumberFormat = "dd-mmm"
    print("Saved on", bill["B1"], "amount", bill["B3"])
    bill.save("bill.xlsx")

for action in ["direct","heading","calculate"]:
    with dnacalc.Engine(now=day(24)) as engine:
        bill = engine.open_workbook("bill.xlsx")
        if action=="heading":
            print(bill["A1"])
        if action=="calculate":
            bill.calculate()
        app = bill.application
        assert app.Calculation == -4105
        date = app.get("Range","B1").Text
        payment = app.get("Range","B3")
        amount = payment.Value2
        print(action, date, amount, payment.Text, bill["B3"], payment.Value2)
        summary = engine.new_workbook()
        summary["A1:B1"] = [["Due now",amount]]
        summary.save("py-"+action+".xlsx")
