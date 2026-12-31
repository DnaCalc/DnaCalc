"""Each trial uses the original two cancellations in pay.xlsx."""
from dnacalc import Engine
from inspect_pay import payments
for task, method, address, shift in [
    ("down", "Insert", "A2:C2", -4121),
    ("right", "Insert", "A2:A3", -4161),
    ("up", "Delete", "A1:C1", -4162),
    ("downone", "Insert", "A3:C3", -4121),
    ("below", "Insert", "A4:C4", -4121),
    ("remove", "Delete", "A2:C2", -4162),
]:
    with Engine() as engine:
        book = engine.open_workbook("pay.xlsx")
        book.application.get("Range", address).call(method, shift)
        book.save(task + ".xlsx")
    print(task, list(payments(task + ".xlsx")))
with Engine() as engine:
    book = engine.open_workbook("plain.xlsx")
    book.application.get("Range", "A2").Font.Strikethrough = True
    book.save("whole.xlsx")
with Engine() as engine:
    book = engine.open_workbook("whole.xlsx")
    book.application.get("Range", "A2:C2").call("Insert", -4121)
    book.save("moved.xlsx")
with Engine() as engine:
    book = engine.open_workbook("moved.xlsx")
    print(book["A3"], book.application.get("Range", "A3").Font.Strikethrough)
