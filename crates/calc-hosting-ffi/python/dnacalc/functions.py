"""Excel's worksheet functions from Python.

    from dnacalc.functions import PMT, SUM, XLOOKUP
    PMT(0.0925 / 12, 240, -250_000)

A list of rows, a NumPy array or a data frame is an array; a flat list is one column. It goes in cells where a parameter
takes only cells, as COUNTIF's does, and always as Cells([...]). An array answer is a list of rows. None is an empty
cell, a CellError an error in a cell, and Missing an argument left out between two commas, or after the last one.
`Functions(locale="de-DE")` gives the same functions with settings of their own.
"""
import keyword
import re
import threading
from ._library import CellError, Cells, Engine, ExcelError, Missing, lib, pack, utf16


class Functions(Engine):
    """Every function as a method, in any case of letters: `excel.PMT(...)`, `excel("T.DIST", 1, 10, True)`."""
    def __call__(self, name, *arguments):
        keep = []
        return self.table("call", self.handle, utf16(name), pack(arguments, keep), len(arguments), single=True)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        name = name.replace("_", ".")  # T_DIST is T.DIST
        return lambda *arguments, **named: self(name, *_placed(self, name, arguments, named))

    def list(self):
        """name, signature, description, fewest and most arguments, volatile, whether DNA Calc calculates it"""
        return self.table("functions", self.handle)

    def parameters(self, name):
        """name, optional, repeats"""
        return self.table("parameters", self.handle, utf16(name))


def parameter_names(parameters):
    """The parameters as Python names: lookup_value, and if_ where Python keeps the word for itself."""
    made = []
    for name, *_ in parameters:
        name = re.sub(r"\W+", "_", name).strip("_").lower() or "value"
        name = "_" + name if name[0].isdigit() else name
        while name in made:
            name += "_"
        made.append(name)
    return [name + "_" if keyword.iskeyword(name) else name for name in made]


def _placed(engine, function, arguments, named):
    """The arguments in Excel's order: those given by name go to their place, and one left out before them is missing."""
    if not named:
        return arguments
    names = parameter_names(engine.parameters(function))
    placed = dict(enumerate(arguments))
    for name, value in named.items():
        if name not in names:
            raise TypeError(f"{function} has no argument {name!r}: it has {', '.join(names)}")
        place = names.index(name)
        if place in placed:
            raise TypeError(f"{function} got two values for {name!r}")
        placed[place] = value
    return [placed.get(place, Missing) for place in range(max(placed) + 1)]


_shared = threading.local()  # an engine works on one thread, so each thread has its own


def __getattr__(name):
    if name.startswith("_") or not name.isupper():
        raise AttributeError(name)

    def call(*arguments, **named):
        if not hasattr(_shared, "engine"):
            _shared.engine = Functions()
        function = name.replace("_", ".")
        return _shared.engine(function, *_placed(_shared.engine, function, arguments, named))
    return call
