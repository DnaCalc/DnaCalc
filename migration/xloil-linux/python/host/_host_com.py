"""
Excel's objects by the names of their members, on Linux: what `to_com()` gives, and what `xloil.app().EnableEvents` and the
like go through. On Windows win32com or comtypes does this. The names and values are Excel's, and both ways to write are here:
`sheet.Range("A1")` and `sheet.Range["A1"]`. They answer in commands, in events and, to read, in worksheet functions. One trap is win32com's own: a member whose
arguments can all be left out is read without them, so `cell.Offset(1, 1)` is `cell.Offset` and then its first cell.
Write `cell.GetOffset(1, 1)`.
"""
import datetime
import re

import xloil_core as core

_known = {}


def _host():
    return core.app().to_com()._own


def _described(own, kind, name):
    """`property` or `method`, and the names of its arguments. None when the class has no such member."""
    key = (kind, name.lower())
    if key not in _known:
        try:
            word, *arguments = core._host_ask(own, name, "describe", [])[1].split()
            _known[key] = word, [(one.rstrip("?"), one.endswith("?")) for one in arguments]
        except Exception as error:
            if "doesn't support this" not in str(error):
                raise
            _known[key] = None
    return _known[key]


def _dated(letter, value):
    if letter == "d" and isinstance(value, (int, float)):
        return datetime.datetime(1899, 12, 30) + datetime.timedelta(milliseconds=round(value * 86_400_000))
    return value


def _ask(own, name, how, given):
    """Dates are datetimes and arrays are tuples of rows, as win32com gives them."""
    kind, value = core._host_ask(own, name, how, given)
    if not hasattr(value, "tolist"):
        return _dated(kind, value)
    letters = (letter for letter, times in re.findall(r"([a-z])(\d*)", kind.partition(":")[2]) for _ in range(int(times or 1)))
    rows = value.tolist()
    if any(isinstance(row, list) for row in rows):
        return tuple(tuple(_dated(next(letters, "v"), one) for one in row) for row in rows)
    return tuple(_dated(next(letters, "v"), one) for one in rows)


def _plain(value, left_out):
    if isinstance(value, ExcelObject):
        return value._own
    if value is None:
        return left_out
    if hasattr(value, "to_com"):
        return value.to_com()._own
    return value


class _Member:
    """A method, or a property that needs arguments: it is called, or a property is written with its arguments in brackets."""

    def __init__(self, own, name, how, arguments):
        self._own, self._name, self._how, self._arguments = own, name, how, arguments

    def __call__(self, *given, **named):
        given = [_plain(value, ...) for value in given]
        if named:
            order = [name.lower() for name, _ in self._arguments]
            for name, value in named.items():
                if name.lower() not in order:
                    raise TypeError(f"{self._name} has no argument {name}")
                at = order.index(name.lower())
                given.extend([...] * (at + 1 - len(given)))
                given[at] = _plain(value, ...)
        return _ask(self._own, self._name, self._how, given)

    def __getitem__(self, given):
        return self(*given) if isinstance(given, tuple) else self(given)

    def __setitem__(self, given, value):
        given = given if isinstance(given, tuple) else (given,)
        core._host_ask(self._own, self._name, "put", [_plain(one, ...) for one in given] + [_plain(value, None)])

    def __repr__(self):
        return f"<{self._how} {self._name} of an Excel object>"


class ExcelObject:
    """An object of Excel. Its members are those of Excel's object model, in any case."""

    def __init__(self, own, kind):
        object.__setattr__(self, "_own", own)
        object.__setattr__(self, "_kind", kind)

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        found = _described(self._own, self._kind, name)
        if found:
            word, arguments = found
            if word == "method":
                return _Member(self._own, name, "call", arguments)
            if all(may_be_left_out for _, may_be_left_out in arguments):
                try:
                    return _ask(self._own, name, "get", [])
                except Exception:
                    # `International` answers without its argument in a list alone, and is asked with it: International(5)
                    if not arguments:
                        raise
            return _Member(self._own, name, "get", arguments)
        # win32com's other way to read and write a property that can have arguments: cell.GetAddress(False, False)
        if name[:3] in ("Get", "Set") and _described(self._own, self._kind, name[3:]):
            return _Member(self._own, name[3:], "get" if name[0] == "G" else "put", _described(self._own, self._kind, name[3:])[1])
        raise AttributeError(f"{self._kind}.{name}")

    def __setattr__(self, name, value):
        core._host_ask(self._own, name, "put", [_plain(value, None)])

    def _default(self):
        for name in ("_Default", "Item"):
            found = _described(self._own, self._kind, name)
            if found:
                return _Member(self._own, name, "get" if found[0] == "property" else "call", found[1])
        raise TypeError(f"An Excel {self._kind} can't be called")

    def __call__(self, *given, **named):
        return self._default()(*given, **named)

    def __getitem__(self, given):
        return self._default()[given]

    def __setitem__(self, given, value):
        self._default()[given] = value

    def __len__(self):
        return int(self.Count)

    def __bool__(self):
        return True

    def __iter__(self):
        return (self[at] for at in range(1, len(self) + 1))

    def __repr__(self):
        return f"<Excel {self._kind}>"

    def __eq__(self, other):
        if not isinstance(other, ExcelObject) or self._kind != other._kind:
            return NotImplemented
        if self._kind == "Range":
            whole = (True, True, 1, True)
            return self.GetAddress(*whole) == other.GetAddress(*whole)
        if self is other or self._kind == "Application":
            return True
        if self._kind == "Workbook":
            return self.FullName == other.FullName
        if self._kind in ("Worksheet", "Chart"):
            return self.Name == other.Name and self.Parent == other.Parent
        return False

    __hash__ = None


class Constants:
    """The numbers of Excel's constants by their names, such as xlUp."""

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        try:
            value = int(core._host_ask(_host(), name, "constant", [])[1])
        except Exception as error:
            if "There is no constant" not in str(error):
                raise
            raise AttributeError(name) from None
        setattr(self, name, value)
        return value
