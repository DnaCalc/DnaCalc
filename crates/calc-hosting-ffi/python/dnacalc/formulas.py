"""One Excel formula from Python: its value, its steps, and help for an editor. Places count characters from 0."""
import ctypes as c, datetime, inspect, types, typing
from collections import namedtuple
from ._library import (BOOL, DATE, DAY_0, FUNCTION, NUMBER, TEXT, CellError, ExcelError, Missing, P, Value, fill, given, lib,
                       units, unpack, utf16)
from .functions import Functions

Step = namedtuple("Step", "text value depth start length")
Problem = namedtuple("Problem", "message start length")
Proposal = namedtuple("Proposal", "label kind description start length")
Call = namedtuple("Call", "name signature description argument")
Run = namedtuple("Run", "text role")


def span(text, start, length):
    """A span in 16-bit units, as the library counts, as a span in characters. They differ after a character such as an emoji."""
    data = text.encode("utf-16-le", "surrogatepass")
    first = len(data[:2 * int(start)].decode("utf-16-le", "replace"))
    return first, len(data[2 * int(start):2 * int(start + length)].decode("utf-16-le", "replace"))


def place(text, at):
    return units(text[:at])


def steps(text, table):
    made = []
    for start, length, depth, value in table:
        start, length = span(text, start, length)
        made.append(Step(text[start:start + length].strip(), value, int(depth), start, length))
    return made



KINDS = {float: NUMBER, int: NUMBER, str: TEXT, bool: BOOL, datetime.date: DATE, datetime.datetime: DATE}


def convert(context, held, value, wanted):
    """A cell's value as a parameter's annotation asks for it, or a ValueError. `held` is the same value in C."""
    if typing.get_origin(wanted) is typing.Annotated:
        wanted = typing.get_args(wanted)[0]
    if typing.get_origin(wanted) in (typing.Union, types.UnionType):
        choices = typing.get_args(wanted)
        if (value is None or value is Missing) and type(None) in choices:
            return None
        if any(isinstance(one, type) and type(value) is one for one in choices):
            return value
        for one in choices:
            try:
                if one is not type(None):
                    return convert(context, held, value, one)
            except ValueError as refused:
                why = refused
        raise why
    if value is Missing or wanted in (inspect.Parameter.empty, object) or isinstance(wanted, type) and type(value) is wanted:
        return value
    if getattr(wanted, "__name__", "") == "ndarray":
        import numpy
        rows = value if isinstance(value, list) else [[value]]
        # Of several types it keeps each value as it is: NumPy would make texts of numbers.
        return numpy.array(rows, dtype=None if len({type(one) for row in rows for one in row}) == 1 else object)
    if wanted not in KINDS:
        return value
    made = Value()
    if lib.dna_convert(context, c.byref(held), KINDS[wanted], c.byref(made)):
        raise ValueError(f"{value!r} is no {wanted.__name__}")
    value = unpack(made)
    if wanted is datetime.date:
        return DAY_0.date() + datetime.timedelta(value // 1)
    if wanted is datetime.datetime:
        return DAY_0 + datetime.timedelta(milliseconds=round(value * 86_400_000))
    return round(value) if wanted is int else value


class Formulas(Functions):
    """The functions, and formulas of them."""
    def formula(self, text, **names):
        """A formula, with the values of names it uses: `formula("=PMT(rate/12, 240, -amount)", rate=.09, amount=1e5)`"""
        made = Formula(self, text)
        for index, (name, value) in enumerate(names.items(), 1):
            # On a sheet with a name that no workbook is likely to have.
            made[f"'(values of names)'!A{index}"] = value
            made.name(name, f"='(values of names)'!$A${index}")
        return made

    #: The last exception in a function of your own; None before there was one.
    failure = None

    def function(self, python):
        """A decorator: the Python function becomes a worksheet function of the same name. A parameter's annotation
        (float, int, str, bool, date, datetime, numpy.ndarray) converts what the cell holds, by Excel's rules and with the
        engine's locale for a text. `float | None` gives None for an empty cell. Without an annotation the value comes as it is. An exception gives #VALUE!, and a division by zero #DIV/0!; the last one is kept in `failure`."""
        parameters = list(inspect.signature(python, eval_str=True).parameters.values())
        spread = parameters and parameters[-1].kind is inspect.Parameter.VAR_POSITIONAL

        def argument(context, index, held):
            parameter = parameters[min(index, len(parameters) - 1) if spread else index]
            value = unpack(held)
            if value is Missing and parameter.default is not parameter.empty:
                return parameter.default
            return convert(context, held, value, parameter.annotation)

        def call(_, context, arguments, count):
            keep, answer = [], Value()
            try:
                fill(answer, python(*[argument(context, index, arguments[index]) for index in range(count)]), keep)
            except Exception as why:
                self.failure = why
                fill(answer, CellError.DIV if isinstance(why, ZeroDivisionError) else CellError.VALUE, keep)
            lib.dna_answer(context, c.byref(answer))
        held = FUNCTION(call)
        self.check(lib.dna_define(self.handle, utf16(python.__name__), held, None))
        self._keep[python.__name__.upper()] = held
        return python

    def complete(self, text, caret):
        found = self.table("complete", self.handle, utf16(text), place(text, caret))
        return [Proposal(label, kind, words, *span(text, start, length)) for label, kind, words, start, length in found]

    def call_at(self, text, caret):
        found = self.table("call_at", self.handle, utf16(text), place(text, caret))
        return Call(*found[0][:3], int(found[0][3])) if found else None

    def highlight(self, text):
        spans = [(span(text, start, length), role) for start, length, role in self.table("highlight", self.handle, utf16(text))]
        return [Run(text[start:start + length], role) for (start, length), role in spans]


class Formula:
    """A formula with the cells around it. `formula["B1:B3"] = [1, 2, 3]` gives it cells, on any sheet."""
    def __init__(self, engine, text):
        self.engine, self._text, self._handle = engine, text, P()
        engine.check(lib.dna_formula_new(engine.handle, utf16(text), c.byref(self._handle)))

    @property
    def handle(self):
        return self.engine.own(self._handle, "formula")

    @property
    def text(self):
        return self._text

    @text.setter
    def text(self, text):
        self.engine.check(lib.dna_formula_text(self.handle, utf16(text)))
        self._text = text

    def __setitem__(self, address, value):
        keep = []
        packed = given(value, keep)
        self.engine.check(lib.dna_formula_set(self.handle, utf16(address), packed, len(packed)))

    def name(self, name, meaning):
        self.engine.check(lib.dna_formula_name(self.handle, utf16(name), utf16(meaning)))

    def place(self, address):
        self.engine.check(lib.dna_formula_place(self.handle, utf16(address)))

    @property
    def value(self):
        return self.engine.table("formula_value", self.handle, single=True)

    def shown(self, number_format="General"):
        return self.engine.table("formula_shown", self.handle, utf16(number_format), single=True)

    @property
    def problems(self):
        return [Problem(words, *span(self._text, start, length))
                for start, length, words in self.engine.table("formula_problems", self.handle)]

    @property
    def steps(self):
        return steps(self._text, self.engine.table("formula_steps", self.handle))

    def part(self, text):
        """The value of a part of the formula, as F9 gives it."""
        start = place(self._text, self._text.index(text))
        return self.engine.table("formula_part", self.handle, start, units(text), single=True)

    @property
    def reads(self):
        return [area for area, in self.engine.table("formula_reads", self.handle)]
