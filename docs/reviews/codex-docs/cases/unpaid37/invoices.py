"""A payment export uses 0 for unpaid, 1 for paid and a blank for review."""
from dnacalc import Engine
from typing import Optional

def register(engine):
    seen = []
    def due(amount,paid):
        seen.append((amount,type(paid).__name__,repr(paid)))
        if paid is None:
            return "Check"
        return 0 if paid else amount

    @engine.function
    def OPEN_AMOUNT(amount: float, paid: bool | None):
        return due(amount,paid)

    @engine.function
    def STRICT_AMOUNT(amount: float, paid: bool):
        return due(amount,paid)

    @engine.function
    def OPTIONAL_AMOUNT(amount: float, paid: Optional[bool]):
        return due(amount,paid)

    return seen

for kind,codes in [("export",["0","1",None]),("numbers",[0,1,None]),("logical",[False,True,None])]:
    name = kind+".xlsx"
    with Engine() as engine:
        log = register(engine)
        book = engine.new_workbook()
        book["A1:G1"] = [["Amount","Paid","Union","Optional","Bool","Checked","Text code"]]
        book["A2:A4"] = [750,250,125]
        book["B2:B4"] = codes
        book.application.get("Range","A1:G5").ColumnWidth = 12
        for i in [2,3,4]:
            book[f"C{i}"] = f"=OPEN_AMOUNT(A{i},B{i})"
            book[f"D{i}"] = f"=OPTIONAL_AMOUNT(A{i},B{i})"
            book[f"E{i}"] = f'=IF(ISBLANK(B{i}),"Check",STRICT_AMOUNT(A{i},B{i}))'
            book[f"F{i}"] = f'=IF(ISBLANK(B{i}),"Check",OPEN_AMOUNT(A{i},IF(ISTEXT(B{i}),VALUE(B{i}),B{i})))'
            book[f"G{i}"] = f"=ISTEXT(B{i})"
        book["A5"] = "Due"
        for col in "CDEF":
            book[col+"5"] = f"=SUM({col}2:{col}4)"
        book.calculate(True)
        print(kind,book["A2:G5"])
        print("First invoice",sorted(set(record for record in log if record[0]==750)))
        book.save(name)
    with Engine() as engine:
        register(engine)
        book = engine.open_workbook(name)
        book.calculate(True)
        print("Reopened",book["C5:F5"])
        book.save("again-"+name)
