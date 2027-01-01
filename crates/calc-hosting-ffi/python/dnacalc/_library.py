"""The C library underneath: its functions, and values to and from Python. Nothing but the standard library."""
import ctypes as c, datetime, numbers, os, sys

P, S, I, U, D, L = c.c_void_p, c.c_char_p, c.c_int32, c.c_uint32, c.c_double, c.c_uint64


class Value(c.Structure):
    class As(c.Union):
        _fields_ = [("number", D), ("integer", c.c_int64), ("text", P), ("array", P), ("object", L)]
    _anonymous_ = ["as_"]
    _fields_ = [("kind", c.c_uint16), ("state", c.c_uint16), ("length", U), ("as_", As)]


class Table(c.Structure):
    _fields_ = [("rows", U), ("columns", U), ("cells", c.POINTER(Value))]


class Settings(c.Structure):
    _fields_ = [("size", U), ("date_1904", U), ("locale", S), ("now", D), ("seed", L), ("processor", U), ("excel_version", U)]


def utf16(text):
    """A name, address, formula or path for the library, which ends at a zero."""
    if "\0" in text:
        raise ValueError(f"a zero character in {text!r}")
    return text.encode("utf-16-le", "surrogatepass") + b"\0\0"


def units(text):
    """The length of a text as the library counts it, in 16-bit units."""
    return len(text) + sum(one > "\uffff" for one in text)


FUNCTION = getattr(c, "WINFUNCTYPE", c.CFUNCTYPE)(None, P, P, c.POINTER(Value), U)

#: What each library adds to the one before it.
FUNCTIONS = {
    "engine_new": [P, P], "engine_free": [P], "processor": [P], "excel_version": [P], "last_error": [P], "length": [P], "free": [P],
    "call": [P, S, P, U, P], "functions": [P, P], "parameters": [P, S, P],
}
FORMULAS = {
    "formula_new": [P, S, P], "formula_free": [P], "formula_text": [P, S], "formula_place": [P, S],
    "formula_set": [P, S, P, U], "formula_name": [P, S, S], "formula_value": [P, P], "formula_shown": [P, S, P],
    "formula_problems": [P, P], "formula_steps": [P, P], "formula_part": [P, U, U, P], "formula_reads": [P, P],
    "complete": [P, S, U, P], "call_at": [P, S, U, P], "highlight": [P, S, P],
    "define": [P, S, FUNCTION, P], "convert": [P, P, U, P], "answer": [P, P],
}
WORKBOOKS = {
    "allow_macros": [P, U], "workbook_new": [P, P], "workbook_open": [P, S, P], "workbook_save": [P, S], "workbook_close": [P],
    "enter": [P, S, S], "set": [P, S, P, U], "get": [P, S, P], "why": [P, S, P], "calculate": [P, I],
    "workbook_formula": [P, S, P], "workbook_steps": [P, S, P], "workbook_part": [P, S, U, U, P],
    "class": [P, L, P], "member": [P, L, S, I, P, U, P], "release": [P, L],
}
NOTHING = {"free", "formula_free", "answer", "release"}


def load():
    """The largest of the three libraries that lies in this package or that the system finds; DNACALC_LIBRARY names another."""
    named = os.environ.get("DNACALC_LIBRARY")
    shape = {"win32": "{}.dll", "darwin": "lib{}.dylib"}.get(sys.platform, "lib{}.so")
    files = [shape.format(one) for one in ("dnacalc", "dnacalc_formulas", "dnacalc_functions")]
    here = os.path.dirname(os.path.abspath(__file__))
    beside = [path for path in (os.path.join(here, file) for file in files) if os.path.exists(path)]
    for path in [named] if named else beside or files:
        try:
            return getattr(c, "WinDLL", c.CDLL)(path)
        except OSError as why:
            missing = why
    raise missing


lib = load()
for group in (FUNCTIONS, FORMULAS, WORKBOOKS):
    if hasattr(lib, "dna_" + next(reversed(group))):
        for name, types in group.items():
            function = getattr(lib, "dna_" + name)
            function.argtypes, function.restype = types, None if name in NOTHING else P if name == "last_error" else c.c_size_t if name == "length" else I

EMPTY, NUMBER, TEXT, BOOL, ERROR, ARRAY, MISSING, INTEGER, DATE, CURRENCY, OBJECT, RANGE = range(12)
ERRORS = {2000: "#NULL!", 2007: "#DIV/0!", 2015: "#VALUE!", 2023: "#REF!", 2029: "#NAME?", 2036: "#NUM!", 2042: "#N/A",
          2043: "#GETTING_DATA", 2045: "#SPILL!", 2046: "#CONNECT!", 2047: "#BLOCKED!", 2049: "#FIELD!",
          2050: "#CALC!", 2051: "#BUSY!"}


class ExcelError(Exception):
    """A call that DNA Calc refused. An error in a cell is a value, a CellError."""


class CellError:
    """An error as a cell holds it, such as #DIV/0!."""
    def __init__(self, number):
        self.number = number

    def __eq__(self, other):
        return isinstance(other, CellError) and self.number == other.number

    def __hash__(self):
        return hash(self.number)

    def __repr__(self):
        return ERRORS.get(self.number, f"error {self.number}")


CellError.NULL, CellError.DIV, CellError.VALUE, CellError.REF, CellError.NAME, CellError.NUM, CellError.NA = map(
    CellError, (2000, 2007, 2015, 2023, 2029, 2036, 2042))


class Cells(list):
    """Values that go to a function in cells. Other lists do so only where a parameter takes nothing else."""


class _Missing:
    def __repr__(self):
        return "MISSING"

    def __bool__(self):
        return False


#: An argument left out, and a part of a formula that was not needed. As the last argument it is the comma with nothing
#: after it in `=MATCH(5, A1:A9, )`, which is not the same as no comma: that one looks for the exact value.
Missing = _Missing()


class _Unsupported:
    def __repr__(self):
        return "UNSUPPORTED"


#: What a cell gives when its formula uses something DNA Calc cannot do yet. `Workbook.why` has the reason.
Unsupported = _Unsupported()


def plain(values):
    """A NumPy array or a pandas column or frame as lists; anything else as it is."""
    values = values.to_numpy() if hasattr(values, "to_numpy") else values
    kind = getattr(getattr(values, "dtype", None), "kind", "")
    if kind and kind in "mM":  # NumPy counts dates in units of its own
        values = values.astype(kind + "8[us]")
    return values.tolist() if hasattr(values, "tolist") else values


def given(value, keep):
    """What an assignment to cells gives them. A list of rows keeps its shape, which the cells must have; a flat list fills a
    row or a column."""
    value = plain(value)
    if isinstance(value, (list, tuple)):
        if any(isinstance(row, (list, tuple)) for row in value):
            return pack([value], keep)
        if value:
            return pack(value, keep)
        raise ValueError("there are no values")
    return pack([value], keep)


def cells(values, keep):
    """Rows of values as C cells. A flat list is one column; NumPy arrays and data frames work as rows."""
    values = plain(values)
    if not hasattr(values, "__iter__"):
        raise TypeError(f"a cell cannot hold {values!r}")
    rows = [list(row) if isinstance(row, (list, tuple)) else [row] for row in values]
    if not rows or len({len(row) for row in rows}) != 1:
        raise ValueError("each row needs the same number of values, and at least one")
    packed = (Value * (len(rows) * len(rows[0])))()
    index = 0
    for row in rows:
        for one in row:
            fill(packed[index], one, keep)
            index += 1
    keep.append(packed)
    return len(rows), len(rows[0]), packed


def fill(v, value, keep):
    """Write one Python value into a C value."""
    if type(value) is not float and hasattr(type(value), "dtype") and getattr(value, "ndim", None) == 0:
        value = plain(value)  # one NumPy value
    if type(value) is float:
        v.kind, v.number = NUMBER, value
    elif value is None:
        v.kind = EMPTY
    elif value is Missing:
        v.kind = MISSING
    elif isinstance(value, bool):
        v.kind, v.integer = BOOL, value
    elif isinstance(value, numbers.Number):  # Decimal and Fraction too
        v.kind, v.number = NUMBER, float(value)
        if isinstance(value, int) and int(v.number) != value:
            raise ValueError(f"{value} has more digits than a number in a cell holds; give it as a text")
    elif isinstance(value, CellError):
        v.kind, v.integer = ERROR, value.number
    elif isinstance(value, str):
        data = value.encode("utf-16-le", "surrogatepass")
        keep.append(data)
        v.kind, v.length, v.text = TEXT, len(data) // 2, c.cast(data, P).value
    elif isinstance(value, datetime.date):  # and datetime.datetime
        v.kind, v.number = DATE, serial(value)
    elif isinstance(value, datetime.timedelta):
        v.kind, v.number = NUMBER, value / DAY
    elif isinstance(value, datetime.time):
        v.kind, v.number = NUMBER, serial(datetime.datetime.combine(DAY_0, value, value.tzinfo))
    elif value is Unsupported:
        v.kind, v.state = EMPTY, 4  # which the library refuses, with the reason
    elif hasattr(value, "_number"):
        v.kind, v.object = OBJECT, value._number
    else:
        rows, columns, packed = cells(value, keep)
        table = Table(rows, columns, packed)
        keep.append(table)
        v.kind, v.array = RANGE if isinstance(value, Cells) else ARRAY, c.addressof(table)


DAY_0, DAY = datetime.datetime(1899, 12, 30), datetime.timedelta(1)


def serial(date):
    """The days from 30 December 1899. A cell has no time zone, so a time that has one is refused."""
    at = date if isinstance(date, datetime.datetime) else datetime.datetime(date.year, date.month, date.day)
    if at.tzinfo is not None:
        raise ValueError(f"{date} has a time zone, and a cell has none: choose the zone and leave it out, as in "
                         "at.astimezone(zone).replace(tzinfo=None)")
    return (at - DAY_0) / DAY


def pack(values, keep):
    packed = (Value * max(1, len(values)))()
    for v, value in zip(packed, values):
        fill(v, value, keep)
    return packed


def unpack(v, wrap=None):
    kind = v.kind
    if kind in (NUMBER, DATE): return v.number
    if kind == EMPTY: return Unsupported if v.state == 4 else None
    if kind == TEXT: return c.string_at(v.text, 2 * v.length).decode("utf-16-le", "surrogatepass")
    if kind == BOOL: return bool(v.integer)
    if kind == ERROR: return CellError(v.integer)
    if kind in (ARRAY, RANGE): return rows(Table.from_address(v.array), wrap)
    if kind == INTEGER: return v.integer
    if kind == CURRENCY: return v.integer / 10000
    if kind == OBJECT: return wrap(v.object)
    return Missing


def rows(table, wrap=None):
    held, width = table.cells, table.columns
    return [[unpack(held[row * width + column], wrap) for column in range(width)] for row in range(table.rows)]


def last_error(engine):
    at = lib.dna_last_error(engine)
    return c.string_at(at, 2 * lib.dna_length(at)).decode("utf-16-le")


PROCESSORS = ("default", "this", "intel", "amd")


class Engine:
    """The settings of the calls. An engine belongs to the thread that made it.

    `processor` chooses whose last bits the answers have, for Intel's and AMD's processors differ there in Excel's
    logarithms, powers, exponentials and trigonometry: "this" machine's own, as Excel has, or a model of "intel" or "amd"
    that is the same on every machine. The default is "this" where the library can use it, and otherwise "amd".
    `excel_version` is the version of Excel whose answers they are, by Microsoft's name for it, 2611 for one; 0 is the
    newest that DNA Calc knows.
    `now`, a datetime or an Excel serial number, holds NOW and TODAY at that time, and `seed` makes RAND repeat."""
    def __init__(self, locale="en-US", now=0.0, seed=0, date_1904=False, processor="default", excel_version=0):
        self.handle, self._keep = None, {}
        if processor not in PROCESSORS:
            raise ExcelError(f"no such processor: {processor!r}")
        made = P()
        now = serial(now) if isinstance(now, datetime.date) else now
        settings = Settings(c.sizeof(Settings), date_1904, utf16(locale), now, seed, PROCESSORS.index(processor), excel_version)
        status = lib.dna_engine_new(c.byref(settings), c.byref(made))
        if status == 2:
            raise ExcelError(f"this library cannot calculate as the processor {processor!r} and Excel version {excel_version or 'newest'}")
        if status:
            raise ExcelError(f"the settings are not valid: {locale!r}")
        self.handle = made

    @property
    def processor(self):
        """Whose last bits the answers have: "this", "intel" or "amd"."""
        return PROCESSORS[lib.dna_processor(self.handle)]

    @property
    def excel_version(self):
        """The version of Excel whose answers it gives, 2611 for one."""
        return lib.dna_excel_version(self.handle)

    def check(self, status):
        if status:
            why = last_error(self.handle) if status != 4 else ""
            raise ExcelError(why or "an engine works only on the thread that made it")

    def own(self, handle, what):
        """The handle of a thing of this engine, unless it or the engine is closed."""
        if not (self.handle and handle):
            raise ExcelError(f"the {what if self.handle else 'engine'} is closed")
        return handle

    def table(self, function, *arguments, wrap=None, single=False):
        """Call a function that answers a table: its rows, or with `single` one value for a table of one cell."""
        answer = c.POINTER(Table)()
        self.check(getattr(lib, "dna_" + function)(*arguments, c.byref(answer)))
        try:
            held = answer.contents
            if single and held.rows == held.columns == 1:
                return unpack(held.cells[0], wrap)
            return rows(held, wrap)
        finally:
            lib.dna_free(answer)

    def close(self):
        """Free the engine with all its workbooks and formulas. Refused, with everything left open, on another thread than the
        engine's and from a function that a calculation calls."""
        if self.handle:
            self.check(lib.dna_engine_free(self.handle))
            self.handle = None

    def __del__(self):
        if self.handle:
            lib.dna_engine_free(self.handle)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()
