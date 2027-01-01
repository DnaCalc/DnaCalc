"""What the Python wrapper promises beyond the guide's examples. `cargo xtask libraries` runs it with the packed wheel; by hand:

    DNACALC_LIBRARY=target/debug/libdnacalc.so PYTHONPATH=crates/calc-hosting-ffi/python python3 crates/calc-hosting-ffi/tests/cases.py

cases.js and Cases/Program.cs in dotnet/examples have the same names for the same promises."""
import datetime, decimal, os, tempfile, threading, typing
import dnacalc
from dnacalc import CellError, Engine, ExcelError, Missing

DATE = datetime.date
try:
    import numpy
except ImportError:
    numpy = None


def refused(work, *words, of=ExcelError):
    try:
        work()
    except of as why:
        assert all(word in str(why) for word in words), why
    else:
        raise AssertionError("it was not refused")


def activated_workbook_and_sheet_last(engine):
    first, second = engine.new_workbook(), engine.new_workbook()
    excel = first.application
    first["A1"], second["A1"] = "first", "second"
    excel.Workbooks.get("Item", 2).call("Activate")
    assert excel.get("Range", "A1").Value == "second"
    assert excel.ActiveWorkbook.Name == "Book2"
    sheet = excel.ActiveWorkbook.Worksheets.call("Add")
    assert excel.ActiveSheet.Name == sheet.Name
    assert first.application.get("Range", "A1").Value == "first"


def an_object_goes_to_every_workbook_of_its_engine(engine):
    first, second = engine.new_workbook(), engine.new_workbook()
    first["A1"] = 5
    from_first = first.application.get("Range", "A1")
    second.application.get("Range", "C3").call("Select")
    from_first.call("Copy", second.application.get("Range", "B2"))
    assert second["B2"] == 5
    excel = first.application
    first.close()
    assert excel.Workbooks.Count == 1
    refused(lambda: first["A1"], "the workbook is closed")
    with Engine() as other:
        stranger = other.new_workbook().application.get("Range", "A1")
        refused(lambda: second.application.call("Union", stranger, stranger), "released")


def a_refused_close_leaves_the_workbook_open(engine):
    book, said = engine.new_workbook(), []

    @engine.function
    def CLOSING():
        for one in (book, engine):
            try:
                one.close()
            except ExcelError as why:
                said.append(str(why))
        return 1

    book["A1"] = "=CLOSING()"
    assert book["A1"] == 1 and len(said) == 2, said
    book["A2"] = 7

    def elsewhere():
        for one in (book, engine):
            refused(one.close, "thread")
    thread = threading.Thread(target=elsewhere)
    thread.start(), thread.join()
    assert book["A2"] == 7


def rows_must_have_the_shape_of_the_cells(engine):
    book, formula = engine.new_workbook(), engine.formula("=SUM(A1:B3)")
    for cells in (book, formula):
        refused(lambda: cells.__setitem__("A1:B3", [[1, 2, 3], [4, 5, 6]]), "3 rows of 2 cells", "2 rows of 3 values")
        cells["A1:B3"] = [[1, 2], [3, 4], [5, 6]]
        cells["A1:B1"] = [1, 2]  # a flat list fills a row too
    assert book["A1:B3"] == [[1, 2], [3, 4], [5, 6]]


def one_formula_in_several_cells_goes_along(engine):
    book = engine.new_workbook()
    book["A1:A3"] = [1, 2, 3]
    book["B1:B3"] = "=A1*10"
    assert book["B1:B3"] == [[10], [20], [30]] and book.formula("B3") == "=A3*10"


def names_of_a_formula_keep_out_of_its_sheets(engine):
    formula = engine.formula("=fee+Names!A1", fee=5)
    formula["Names!A1"] = 100
    assert formula.value == 105
    refused(lambda: engine.formula("=Q1", Q1=5), "address")
    refused(lambda: engine.function(type("", (), {"__name__": "SUM", "__call__": lambda self, x: x})()), "Excel")


def parameters_are_read_as_excel_reads_them(engine):
    seen = []

    @engine.function
    def AMOUNT(x: float): seen.append(x); return 1
    @engine.function
    def FLAG(x: bool): seen.append(x); return 1
    @engine.function
    def DUE(x: DATE): seen.append(x); return 1
    @engine.function
    def LABEL(x: str): seen.append(x); return 1
    @engine.function
    def MAYBE(x: float | None = 3): seen.append(x); return 1
    @engine.function
    def PAID(x: typing.Optional[bool]): seen.append(x); return 1

    book = engine.new_workbook()
    book["A1:A6"] = ["1.200,50", "FALSE", "31.12.2026", 0.5, None, "0"]
    for formula, expected in {
        "=AMOUNT(A1)": 1200.5, "=AMOUNT(A5)": 0.0, "=FLAG(A2)": False, "=FLAG(A6)": False, "=DUE(A3)": DATE(2026, 12, 31), "=LABEL(A4)": "0,5",
        "=LABEL(A5)": "", "=LABEL(TRUE)": "TRUE", "=MAYBE(A5)": None, "=MAYBE()": 3, "=MAYBE(A1)": 1200.5, "=PAID(A6)": False, "=PAID(A5)": None,
    }.items():
        seen.clear()
        book["C1"] = formula
        assert (book["C1"], [*map(repr, seen)]) == (1, [repr(expected)]), (formula, seen, engine.__dict__.get("failure"))
    for formula in ("=AMOUNT(\"no\")", "=AMOUNT(1/0)", "=AMOUNT({1,2})", "=LABEL(1/0)"):
        book["C1"] = formula
        assert book["C1"] == CellError.VALUE, formula


def values_that_a_cell_cannot_hold_are_refused(engine):
    book = engine.new_workbook()
    zone = datetime.timezone(datetime.timedelta(hours=2))
    refused(lambda: book.__setitem__("A1", 9007199254740993), "digits", of=ValueError)
    refused(lambda: book.__setitem__("A1", datetime.datetime(2026, 1, 1, tzinfo=zone)), "time zone", of=ValueError)
    book["B1"] = '=STOCKHISTORY("MSFT", 46000)'
    refused(lambda: book.__setitem__("A1", book["B1"]), "why")
    book["A1:A4"] = [2**60, decimal.Decimal("1.25"), datetime.timedelta(hours=36), datetime.time(18)]
    assert book["A1:A4"] == [[2.0**60], [1.25], [1.5], [0.75]]


def numpy_values_go_as_they_are(engine):
    if numpy is None:
        return
    book = engine.new_workbook()
    days = numpy.array(["2026-12-31T12:00", "NaT"], dtype="datetime64[ns]")
    book["A1:A2"] = days
    book["A3"] = days[0]
    book["A4:A7"] = [numpy.int64(3), numpy.float32(0.5), numpy.longdouble(2), numpy.timedelta64(12, "h")]
    book["A8"] = numpy.bool_(True)
    assert book["A1:A8"] == [[46387.5], [None], [46387.5], [3], [0.5], [2], [0.5], [True]], book["A1:A8"]
    assert engine.SUM(numpy.array([1, 2], dtype=numpy.longdouble)) == 3
    kinds = []

    @engine.function
    def TAKES(x: numpy.ndarray):
        kinds.append((x.dtype.kind, x[0, -1]))
        return numpy.count_nonzero(x == x)

    book["C1:D1"] = ["Milk", 75]
    book["C2"] = "=TAKES(C1:D1)+TAKES(A4:A6)"
    assert book["C2"] == 5 and kinds == [("O", 75), ("f", 3)], kinds


def dates_before_march_1900_and_from_1904(engine):
    book = engine.new_workbook()
    book["A1:A3"] = [DATE(1900, 1, 1), DATE(1900, 2, 28), DATE(1900, 3, 1)]
    assert book["A1:A3"] == [[1], [59], [61]]
    with Engine(date_1904=True, now=datetime.datetime(2026, 12, 31, 6)) as macs:
        assert macs.DAY(DATE(2026, 12, 31)) == 31 and macs.DAY(macs.TODAY()) == 31 and macs.YEAR(macs.NOW()) == 2026


def a_date_of_a_function_is_the_same_day_in_a_workbook_from_1904(engine):
    @engine.function
    def FELLDUE():
        return DATE(2026, 12, 31)

    @engine.function
    def FIRSTOFYEAR(day: datetime.date):
        return day.replace(month=1, day=1)
    book = engine.new_workbook()
    book.application.ActiveWorkbook.Date1904 = True
    book["A1"], book["A2"], book["A3"] = '=TEXT(FELLDUE(),"yyyy-mm-dd")', '=TEXT(FIRSTOFYEAR(FELLDUE()),"yyyy-mm-dd")', "=FELLDUE()-DATE(2026,12,31)"
    assert book["A1:A3"] == [["2026-12-31"], ["2026-01-01"], [0]]


def the_last_comma_counts(engine):
    codes, prices = [100, 200, 300], [5, 6, 7]
    assert engine.MATCH(250, codes) == 2
    assert engine.MATCH(250, codes, Missing) == CellError.NA == engine.formula("=MATCH(250,{100;200;300},)").value


def steps_and_reads_are_those_of_the_value(engine):
    formula = engine.formula("=RAND()+A1")
    value = formula.value
    assert formula.steps[-1].value == value == formula.steps[-1].value
    assert formula.reads == ["Sheet1!A1"]


def a_saved_workbook_is_its_new_file(engine):
    with tempfile.TemporaryDirectory() as folder:
        book, path = engine.new_workbook(), os.path.join(folder, "Orders.xlsx")
        book["A1"] = '=CELL("filename",A1)'
        book.application.Worksheets.call("Add").Name = "Last"
        assert book.application.ActiveWorkbook.Saved is False
        book.save(path)
        assert book["Sheet1!A1"].endswith("[Orders.xlsx]Sheet1") and book.application.ActiveWorkbook.Saved is True
        again = engine.open_workbook(path)
        assert again["Sheet1!A1"].endswith("[Orders.xlsx]Sheet1")
        assert again.application.ActiveSheet.Name == "Last"
        assert engine.new_workbook().application.ActiveWorkbook.Name == "Book2"


def a_table_takes_in_what_is_written_below_it(engine):
    book = engine.new_workbook()
    book["A1:B2"] = [["Item", "Price"], ["Milk", 20]]
    book.application.ActiveSheet.ListObjects.call("Add", 1, book.application.get("Range", "A1:B2"), Missing, 1)
    book["A3:B3"] = [["Bread", 15]]
    book["D1"] = "=SUM(Table1[Price])"
    assert book["D1"] == 35


def a_linked_workbook_follows_the_open_one(engine):
    with tempfile.TemporaryDirectory() as folder:
        prices, order = engine.new_workbook(), engine.new_workbook()
        prices["A1:B3"] = [["Milk", 150], ["Tea", 65], ["Bread", 200]]
        prices.save(os.path.join(folder, "Prices.xlsx"))
        order["A1"] = "Milk"
        order["B1"] = "=XLOOKUP(A1,'[Prices.xlsx]Sheet1'!A1:A3,'[Prices.xlsx]Sheet1'!B1:B3)"
        order["B2"] = "=B1*3"
        assert order["B2"] == 450
        prices["B1"] = 250
        assert order["B2"] == 750
        # The saved link has the whole list, and not only the price that was looked up.
        order.save(os.path.join(folder, "Order.xlsx"))
        order["A1"] = "Tea"
        assert order["B2"] == 195
        with Engine() as other:
            alone = other.open_workbook(os.path.join(folder, "Order.xlsx"))
            alone["A1"] = "Bread"
            assert alone["B2"] == 600
        # A price that DNA Calc cannot calculate is no price of 0.
        prices["B2"] = '=INDEX(STOCKHISTORY("MSFT",46000,46000,0,0,1),1,1)'
        assert order["B2"] is dnacalc.Unsupported and "=SUM" not in str(order.why("B2"))
        order["C1"] = "=SUM('[Prices.xlsx]Sheet1'!B1:B3)"
        assert order["C1"] is dnacalc.Unsupported
        order.save(os.path.join(folder, "Order.xlsx"))
        with Engine() as other:
            alone = other.open_workbook(os.path.join(folder, "Order.xlsx"))
            alone.calculate(True)
            assert alone["C1"] == CellError.NA


def two_open_workbooks_of_one_name_are_told_apart(engine):
    with tempfile.TemporaryDirectory() as folder:
        paths = [os.path.join(folder, month, "Sales.xlsx") for month in ("January", "February")]
        for path in paths:
            os.mkdir(os.path.dirname(path))
            book = engine.new_workbook()
            book.save(path)
        books = book.application.Workbooks
        refused(lambda: books.get("Item", "Sales.xlsx"), "whole path")
        assert books.get("Item", paths[1]).FullName == paths[1]


def arguments_are_given_by_name(engine):
    from dnacalc import functions
    assert abs(engine.PMT(rate=0.01, nper=12, pv=-1000) - 88.84878867834168) < 1e-9
    assert engine.XLOOKUP("x", ["a"], [1], if_not_found="none", match_mode=0) == "none"
    assert functions.ROUND(2.5, num_digits=0) == 3
    # One left out on the way is missing, as between two commas.
    assert engine.PMT(0.01, 12, -1000, type=1) == engine.PMT(0.01, 12, -1000, Missing, 1)
    refused(lambda: engine.PMT(0.01, periods=12), "PMT has no argument 'periods'", "nper", of=TypeError)
    refused(lambda: engine.PMT(0.01, rate=0.02), "two values", of=TypeError)


def a_color_that_could_not_be_decided_is_not_given(engine):
    book = engine.new_workbook()
    sheet = book.application
    sheet.get("Range", "A1").FormatConditions.call("Add", 2, Missing, '=STOCKHISTORY("MSFT",46000)>1').Interior.Color = 255
    sheet.get("Range", "A2").FormatConditions.call("Add", 2, Missing, "=TRUE").Interior.Color = 255
    refused(lambda: sheet.get("Range", "A1").DisplayFormat.Interior.Color, "could not be calculated")
    assert sheet.get("Range", "A2").DisplayFormat.Interior.Color == 255


def a_conditional_format_calls_a_function_of_the_script(engine):
    @engine.function
    def LATE(days: float):
        return days > 30
    book = engine.new_workbook()
    sheet = book.application
    book["A1"], book["A2"] = 5.0, 40.0
    sheet.get("Range", "A1:A2").FormatConditions.call("Add", 2, Missing, "=LATE($A1)").Interior.Color = 255
    assert [sheet.get("Range", cell).DisplayFormat.Interior.Color for cell in ("A1", "A2")] == [16777215, 255]


def a_shown_number_format_is_given_in_the_regions_own_words(_):
    with Engine(locale="de-DE") as german:
        book = german.new_workbook()
        book["B1"] = 150.0
        cell = book.application.get("Range", "B1")
        cell.NumberFormat = '"EUR "0.00'
        # Excel 16.0.20729: a conditional format's number format shows in Text, and DisplayFormat keeps the cell's own.
        cell.FormatConditions.call("Add", 2, Missing, "=B1>100").NumberFormat = '"USD "0.00'
        assert cell.Text == "USD 150,00"
        assert (cell.DisplayFormat.NumberFormat, cell.DisplayFormat.NumberFormatLocal) == ('"EUR "0.00', '"EUR "0,00')


def the_last_failure_is_none_before_there_was_one(engine):
    assert engine.failure is None

    @engine.function
    def HALF(score: float):
        return 1 / score
    book = engine.new_workbook()
    book["A1"], book["A2"] = "=HALF(2)", "=HALF(0)"
    assert book["A1"] == 0.5 and book["A2"] == CellError.DIV and isinstance(engine.failure, ZeroDivisionError)


def a_spill_is_read_by_its_first_cell(engine):
    book = engine.new_workbook()
    book["D1"] = "=SEQUENCE(2,2)"
    assert book["D1#"] == [[1, 2], [3, 4]] and book["Sheet1!D1#"] == book["D1:E2"]
    refused(lambda: book["A1#"], "fills no others")


if __name__ == "__main__":
    failed = []
    for name, case in list(globals().items()):
        if callable(case) and getattr(case, "__module__", "") == "__main__" and name not in ("refused",):
            engine = Engine(locale="de-DE" if case is parameters_are_read_as_excel_reads_them else "en-US")
            try:
                case(engine)
                engine.close()
            except Exception:
                import traceback
                traceback.print_exc()
                failed.append(name)
    raise SystemExit(f"FAILED: {', '.join(failed)}" if failed else print("ok"))
