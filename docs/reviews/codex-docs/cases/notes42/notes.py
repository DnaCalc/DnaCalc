"""Make two small sets of print examples with the published Python wheel."""
from dnacalc import Engine

def make(file, mode, open_note, filter_rows=False, hide=False, area=None, normal=False):
    with Engine() as engine:
        book = engine.new_workbook()
        if normal:
            book["A1:B4"] = [["Order", "Units"], ["Red", 15], ["Blue", 20], ["Gold", 10]]
        else:
            book["A1:B4"] = [["Depot", "Sale"], ["North", 150], ["South", 200], ["North", 65]]
        book["A5"] = "Total"
        book["B5"] = "=SUBTOTAL(109,B2:B4)"
        app = book.application
        sheet = app.ActiveSheet
        app.get("Range", "A1:E10").ColumnWidth = 15
        comment = app.get("Range", "B3")
        comment.call("AddComment", "HOLD for deposit" if normal else "South rebate 45")
        comment.Comment.Visible = open_note
        if filter_rows:
            app.get("Range", "A1:B4").call("AutoFilter", 1, "North")
        if hide:
            comment.EntireRow.Hidden = True
        if area:
            sheet.PageSetup.PrintArea = area
        sheet.PageSetup.PrintComments = mode
        book.calculate(True)
        book.save(file + ".xlsx")

if __name__ == "__main__":
    for name, mode in [("dispatch", 16), ("none", -4142), ("end", 1)]:
        make(name, mode, True, area="$A$1:$E$10", normal=True)
    make("north", 1, False, filter_rows=True)
    make("public", -4142, False, filter_rows=True)
    make("hidden", 1, False, hide=True)
    make("both", 1, False)
