"""DNA Calc from Python: workbooks, formulas and Excel's worksheet functions, over the C library."""
import ctypes as c, os
from ._library import CellError, Cells, ExcelError, Missing, P, cells, lib, pack
from .formulas import Formula, Formulas, Step, place, steps

OFF, GUARDED, UNGUARDED = range(3)


class Engine(Formulas):
    """One application: its settings, its functions and its open workbooks."""
    def __init__(self, macros=OFF, **settings):
        super().__init__(**settings)
        if macros:
            self.check(lib.dna_allow_macros(self.handle, macros))

    def new(self):
        return Book(self, lambda out: lib.dna_book_new(self.handle, out))

    def open(self, path):
        return Book(self, lambda out: lib.dna_book_open(self.handle, os.fsencode(path), out))


class Book:
    """A workbook. `book["B4"]` calculates and reads; an assignment writes, a text that starts with "=" as a formula."""
    def __init__(self, engine, make):
        self.engine, self.handle = engine, P()
        engine.check(make(c.byref(self.handle)))

    def __getitem__(self, address):
        return self.engine.table("get", self.handle, address.encode(), single=True)

    def __setitem__(self, address, value):
        address = address.encode()
        if isinstance(value, str) and value.startswith("="):
            return self.engine.check(lib.dna_enter(self.handle, address, value.encode()))
        keep = []
        _, _, packed = cells(value if isinstance(value, (list, tuple)) or hasattr(value, "tolist") else [value], keep)
        self.engine.check(lib.dna_set(self.handle, address, packed, len(packed)))

    def enter(self, address, text):
        """Type a text into a cell, as a person does: "24 Dec" becomes a date."""
        self.engine.check(lib.dna_enter(self.handle, address.encode(), text.encode()))

    def calculate(self, everything=False):
        self.engine.check(lib.dna_calculate(self.handle, everything))

    def formula(self, cell):
        return self.engine.table("book_formula", self.handle, cell.encode(), single=True)

    def steps(self, cell):
        """How the formula in a cell came to its value, part by part."""
        return steps(self.formula(cell), self.engine.table("book_steps", self.handle, cell.encode()))

    def part(self, cell, text):
        start = place(formula := self.formula(cell), formula.index(text))
        return self.engine.table("book_part", self.handle, cell.encode(), start, len(text.encode()), single=True)

    @property
    def application(self):
        """Excel's object model, with this workbook active."""
        return Member(self, 0)

    def save(self, path):
        self.engine.check(lib.dna_book_save(self.handle, os.fsencode(path)))


class Member:
    """An object of Excel's object model. Its members have Excel's names; one that takes arguments is called."""
    def __init__(self, book, number):
        self.__dict__.update(_book=book, _number=number)

    def _send(self, name, how, arguments):
        keep, book = [], self._book
        packed = pack(arguments, keep)
        for value in packed:
            if value.kind == 11: value.kind = 5  # the object model takes arrays
        return book.engine.table("member", book.handle, self._number, name.encode(), how, packed, len(arguments),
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
        return f"<{self._book.engine.table('class', self._book.handle, self._number, single=True)}>"
