"""DNA Calc from Python: workbooks, formulas and Excel's worksheet functions, over the C library."""
import ctypes as c, os
from ._library import CellError, Cells, ExcelError, Missing, P, Unsupported, given, lib, pack, units, utf16
from .formulas import Formula, Formulas, Step, place, steps

OFF, GUARDED, UNGUARDED = range(3)


class Engine(Formulas):
    """One application: its settings, its functions and its open workbooks."""
    def __init__(self, macros=OFF, **settings):
        super().__init__(**settings)
        self._books = []  # the handles of the open ones
        if macros:
            self.check(lib.dna_allow_macros(self.handle, macros))

    def new_workbook(self):
        return Workbook(self, lambda out: lib.dna_workbook_new(self.handle, out))

    def open_workbook(self, path):
        return Workbook(self, lambda out: lib.dna_workbook_open(self.handle, utf16(os.fspath(path)), out))


class Workbook:
    """A workbook. `book["B4"]` calculates and reads; an assignment writes, a text that starts with "=" as a formula."""
    def __init__(self, engine, make):
        self.engine, self._handle = engine, P()
        engine.own(engine.handle, "engine")
        engine.check(make(c.byref(self._handle)))
        engine._books.append(self._handle)

    @property
    def handle(self):
        return self.engine.own(self._handle, "workbook")

    def __getitem__(self, address):
        return self.engine.table("get", self.handle, utf16(address), single=True)

    def __setitem__(self, address, value):
        address = utf16(address)
        if isinstance(value, str) and value.startswith("="):
            return self.engine.check(lib.dna_enter(self.handle, address, utf16(value)))
        keep = []
        packed = given(value, keep)
        self.engine.check(lib.dna_set(self.handle, address, packed, len(packed)))

    def enter(self, address, text):
        """Type a text into a cell, as a person does: "24 Dec" becomes a date."""
        self.engine.check(lib.dna_enter(self.handle, utf16(address), utf16(text)))

    def calculate(self, everything=False):
        self.engine.check(lib.dna_calculate(self.handle, everything))

    def why(self, address):
        """Why DNA Calc has no value for a cell that gives Unsupported."""
        return self.engine.table("why", self.handle, utf16(address), single=True)

    def formula(self, cell):
        return self.engine.table("workbook_formula", self.handle, utf16(cell), single=True)

    def steps(self, cell):
        """How the formula in a cell came to its value, part by part."""
        return steps(self.formula(cell), self.engine.table("workbook_steps", self.handle, utf16(cell)))

    def part(self, cell, text):
        start = place(formula := self.formula(cell), formula.index(text))
        return self.engine.table("workbook_part", self.handle, utf16(cell), start, units(text), single=True)

    @property
    def application(self):
        """Excel's object model. To ask for it makes this workbook active. What it answers keeps to the workbook that is active
        then: hold it in a variable when a later `Activate` must last."""
        return Member(self, 0).get("Application")

    def save(self, path):
        """Save the workbook as this file, which is its file from then on, as Excel's Save As does."""
        self.engine.check(lib.dna_workbook_save(self.handle, utf16(os.fspath(path))))

    def close(self):
        """Close the workbook without saving it. Closing the engine closes all of its workbooks. Refused, with the workbook left
        open, on another thread than the engine's and from a function that this workbook's calculation calls."""
        if self.engine.handle and self._handle:
            self.engine.check(lib.dna_workbook_close(self._handle))
            self.engine._books.remove(self._handle)
        self._handle = None


class Member:
    """An object of Excel's object model. Its members have Excel's names; one that takes arguments is called."""
    def __init__(self, book, number):
        self.__dict__.update(_book=book, _number=number)

    def __del__(self):
        engine = self._book.engine
        if self._number and engine.handle and engine._books:
            lib.dna_release(engine._books[0], self._number)

    def _through(self):
        """The handle of a workbook that takes the call: the object's own, or when that one is closed any other of the engine,
        for an object such as Application outlives it."""
        book = self._book
        others = book.engine.handle and not book._handle and book.engine._books
        return others[0] if others else book.handle

    def _send(self, name, how, arguments):
        keep, book = [], self._book
        packed = pack(arguments, keep)
        for value in packed:
            if value.kind == 11: value.kind = 5  # the object model takes arrays
        return book.engine.table("member", self._through(), self._number, utf16(name), how, packed, len(arguments),
                                 wrap=lambda number: Member(book, number), single=True)

    def get(self, name, *arguments):
        return self._send(name, 0, arguments)

    def call(self, name, *arguments):
        return self._send(name, 2, arguments)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return self.get(name)

    def __setattr__(self, name, value):
        self._send(name, 1, (value,))

    def __repr__(self):
        return f"<{self._book.engine.table('class', self._through(), self._number, single=True)}>"
