"""Excel's worksheet functions from Python.

    from dnacalc.functions import PMT, SUM, XLOOKUP
    PMT(0.0925 / 12, 240, -250_000)

A list of rows, a NumPy array or a data frame is an array; a flat list is one column. It goes in cells where a parameter
takes only cells, as COUNTIF's does, and always as Cells([...]). An array answer is a list of rows. None is an empty
cell, a CellError an error in a cell, and Missing an argument left out.
`Functions(locale="de-DE")` gives the same functions with settings of their own.
"""
import threading
from ._library import CellError, Cells, Engine, ExcelError, Missing, lib, pack, utf16


class Functions(Engine):
    """Every function as a method, in any case of letters: `excel.PMT(...)`, `excel("T.DIST", 1, 10, True)`."""
    def __call__(self, name, *arguments):
        keep = []
        while arguments and arguments[-1] is Missing and len(arguments) > 1:
            arguments = arguments[:-1]
        return self.table("call", self.handle, utf16(name), pack(arguments, keep), len(arguments), single=True)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        name = name.replace("_", ".")  # T_DIST is T.DIST
        return lambda *arguments: self(name, *arguments)

    def list(self):
        """name, signature, description, fewest and most arguments, volatile, whether DNA Calc calculates it"""
        return self.table("functions", self.handle)

    def parameters(self, name):
        """name, optional, repeats"""
        return self.table("parameters", self.handle, utf16(name))


_shared = threading.local()  # an engine works on one thread, so each thread has its own


def __getattr__(name):
    if name.startswith("_") or not name.isupper():
        raise AttributeError(name)

    def call(*arguments):
        if not hasattr(_shared, "engine"):
            _shared.engine = Functions()
        return _shared.engine(name.replace("_", "."), *arguments)
    return call
