"""
ExcelGUI on Linux: the ribbon of a Python add-in in a host without COM (dc-gm23w). Excel calls the functions that the
ribbon's XML names, for each label, state and picture. Here they are called the same way, and the host gets the finished
XML through its C API function xlDnaRibbon. What the person does on it comes back in a macro.
"""
import asyncio
import base64
import concurrent.futures
import copy
import inspect
import io
import json
import sys
import threading
import weakref
from pathlib import Path
import xml.etree.ElementTree as xml

import xloil_core as core

_XL_DNA_RIBBON = 0x4000 | 0x0D50
_PIECE = 32000  # The longest text of the C API has 32767 characters.
_IDS = ("id", "idQ", "idMso")

# The ribbons that are shown, in order, for each XLL. All of it is used while the lock is held or on the host's thread.
_shown = {}
_changed = set()
# The XLL of each Python file that made a ribbon. A file that is loaded again runs in the macro of any of them.
_owners = {}
_lock = threading.RLock()
_numbers = iter(range(1, sys.maxsize))


class _Future(concurrent.futures.Future):
    """As xlOil's own futures: its result can be waited for, and awaited."""

    def __await__(self):
        return asyncio.wrap_future(self).__await__()


def _on_host_thread(work):
    future = _Future()

    def run():
        try:
            future.set_result(work())
        except Exception as error:
            _report(f"Error in the ribbon: {error}")
            future.set_exception(error)
    if core._host_thread():
        run()
    else:
        core.excel_callback(run)
    return future


def _report(text):
    from .logging import log
    log.error(text, exc_info=sys.exc_info()[0] is not None)


class RibbonControl:
    """
        This object is passed to ribbon callback handlers to indicate which control raised the callback.
    """

    def __init__(self, id, tag):
        self.id = id
        self.tag = tag


class TaskPaneFrame:
    """The frame of a custom task pane, which needs a window of Excel on Windows."""

    def __init__(self, *_):
        raise NotImplementedError("Task panes with Qt or Tk windows are for Excel on Windows")


def _name(tag):
    return tag.rpartition("}")[2]


def _id(element):
    return next((element.get(name) for name in _IDS if element.get(name)), "")


def _text(name, value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if name == "size" and not isinstance(value, str):
        return "large" if int(value) == 1 else "normal"
    if isinstance(value, float) and value.is_integer():
        value = int(value)
    return str(value)


def _picture(element, image):
    """A picture is one of the host's own by name, a PIL image, or the bytes of a file."""
    element.attrib.pop("image", None)
    if isinstance(image, str):
        element.set("imageMso", image)
        return
    if hasattr(image, "save"):
        file = io.BytesIO()
        image.save(file, "PNG")
        image = file.getvalue()
    if isinstance(image, (bytes, bytearray)) and image:
        kinds = {b"\x89": "png", b"G": "gif", b"\xff": "jpeg", b"B": "bmp", b"<": "svg+xml"}
        kind = kinds.get(bytes(image[:1]), "x-icon")
        element.set("image", f"data:image/{kind};base64," + base64.b64encode(image).decode())


class _Ribbon:
    """One ribbon's XML, and what its functions have answered: they are asked once, until a control is invalidated."""

    def __init__(self, text, functions):
        self.source = xml.fromstring(text)
        self.functions = functions.__getitem__ if isinstance(functions, dict) else functions
        # Ids are the ribbon's own. The host needs to tell those of two ribbons apart.
        self.prefix = f"r{next(_numbers)}."
        self.answers = {}
        self.menus = {}

    def call(self, name, *arguments, returns=True):
        try:
            answer = self.functions(name)(*arguments)
            if inspect.iscoroutine(answer):
                if returns:
                    answer.close()
                    raise TypeError("Ribbon callback functions which return a value cannot be async")
                asyncio.run_coroutine_threadsafe(answer, core.get_async_loop())
                return None
            return answer
        except Exception as error:
            # Excel goes on without the answer, too.
            _report(f"Error during ribbon callback {name}: {error!r}")
            return None

    def answer(self, element, what, ask):
        key = (element, what)
        if key not in self.answers:
            self.answers[key] = ask()
        return self.answers[key]

    def asked(self, element, get, *index):
        callback = element.get(get)
        if not callback:
            return None
        return self.answer(element, (get, *index), lambda: self.call(callback, self.control(element), *index))

    @staticmethod
    def control(element):
        return RibbonControl(_id(element), element.get("tag", ""))

    def finished(self):
        whole = copy.deepcopy(self.source)
        self.finish(self.source, whole)
        return whole

    def finish(self, source, finished):
        for own, child in list(zip(source, finished)):
            self.finish(own, child)
        # A menu that is written when it opens in Excel is there from the start here.
        if source.get("getContent"):
            finished.tag = finished.tag.replace("dynamicMenu", "menu")
            self.content(source, finished)
        if finished.get("id") and _name(finished.tag) != "item":
            finished.set("id", self.prefix + finished.get("id"))
        load = self.source.get("loadImage")
        if load and source.get("image"):
            _picture(finished, self.answer(source, "image", lambda: self.call(load, source.get("image"))))
        for get in [name for name in source.attrib if name.startswith("get")]:
            finished.attrib.pop(get, None)
            if get == "getContent" or get.startswith("getItem") and get != "getItemCount":
                continue
            value = self.asked(source, get)
            if value is None:
                continue
            name = get[3].lower() + get[4:]
            if name == "image":
                _picture(finished, value)
            elif name == "itemCount":
                self.items(source, finished, int(value))
            else:
                finished.set(name, _text(name, value))

    def items(self, source, finished, count):
        for old in [child for child in finished if _name(child.tag) == "item"]:
            finished.remove(old)
        space = finished.tag[:-len(_name(finished.tag))]
        for index in range(count):
            item = xml.Element(space + "item")
            item.set("id", str(self.asked(source, "getItemID", index) or f"{source.get('id')}.{index}"))
            for name in ("Label", "Screentip", "Supertip"):
                value = self.asked(source, "getItem" + name, index)
                if value is not None:
                    item.set(name.lower(), _text(name, value))
            _picture(item, self.asked(source, "getItemImage", index))
            finished.insert(index, item)

    def content(self, source, finished):
        if source not in self.menus:
            text = self.asked(source, "getContent")
            if not text:
                return
            self.menus[source] = xml.fromstring(text)
        menu = self.menus[source]
        whole = copy.deepcopy(menu)
        self.finish(menu, whole)
        space = finished.tag[:-len(_name(finished.tag))]
        for element in whole.iter():
            element.tag = space + _name(element.tag)
        finished.extend(whole)

    def find(self, id):
        for root in (self.source, *self.menus.values()):
            for element in root.iter():
                if _id(element) == id:
                    return element
        return None

    def forget(self, id=""):
        self.answers = {key: value for key, value in self.answers.items() if id and _id(key[0]) != id}
        self.menus = {menu: held for menu, held in self.menus.items() if id and _id(menu) != id}

    def heard(self, told):
        element = self.find(told["id"][len(self.prefix):] if told["id"].startswith(self.prefix) else told["id"])
        if element is None:
            return
        how, value = told["event"], told.get("value")
        # What the person set stays, until the control is invalidated.
        kept = {"toggle": {"getPressed": value}, "text": {"getText": value},
                "select": {"getSelectedItemID": value, "getSelectedItemIndex": told.get("index")}}
        for get, now in kept.get(how, {}).items():
            if element.get(get):
                self.answers[(element, (get,))] = now
        arguments = {"toggle": (value,), "text": (value,), "select": (value, told.get("index"))}.get(how, ())
        callback = element.get("onChange" if how == "text" else "onAction")
        if callback:
            self.call(callback, self.control(element), *arguments, returns=False)


def _joined(ribbons):
    """The host shows one ribbon for each XLL, which may have several."""
    whole, tabs = None, None
    for ribbon in ribbons:
        part = ribbon.finished()
        more = part.find("./{*}ribbon/{*}tabs")
        if whole is None or tabs is None and more is not None:
            whole, tabs = part, more
        elif more is not None:
            space = whole.tag[:-len(_name(whole.tag))]
            for element in more.iter():
                element.tag = space + _name(element.tag)
            tabs.extend(more)
    return "" if whole is None else xml.tostring(whole, encoding="unicode")


def _change(xll):
    with _lock:
        if xll in _changed:
            return
        _changed.add(xll)
    core._ring_ribbon(xll)


def _serve(xll):
    """The macro of the XLL runs: after the person used its ribbon, and when the ribbon is to be shown."""
    while True:
        told = core.call(_XL_DNA_RIBBON)
        if not isinstance(told, str) or not told.startswith("{"):
            break
        told = json.loads(told)
        ribbons = _shown.get(xll, [])
        # A built-in control has the same id in every ribbon.
        own = [one for one in ribbons if told["id"].startswith(one.prefix)] or [one for one in ribbons if one.find(told["id"]) is not None]
        if own:
            own[0].heard(told)
    if xll not in _changed:
        return
    _changed.discard(xll)
    text = _joined(_shown.get(xll, []))
    if len(text) > _PIECE:
        text = [[text[at:at + _PIECE]] for at in range(0, len(text), _PIECE)]
    if core.call(_XL_DNA_RIBBON, text, core._ribbon_macro(xll)) is not True:
        _report("This host has no ribbon for add-ins")


def _closed(xll):
    """The XLL is unloaded, and the host has taken its ribbon away."""
    _shown.pop(xll, None)
    for file in [file for file, owner in _owners.items() if owner == xll]:
        del _owners[file]
    _changed.discard(xll)


class ExcelGUI:
    """
        An `ExcelGUI` puts tabs, groups and buttons on the ribbon.

        The methods can be called from any thread. They return futures, whose result can be waited for or awaited.
        Task panes with Qt or Tk windows need Excel on Windows.

        Parameters
        ----------

        name: str
            The add-in's name. If None, the name of the file that creates the object.

        ribbon: str
            The ribbon's XML, as Microsoft's documentation describes it.

        funcmap: Func[str -> callable] or Dict[str, callable]
            Gives the function for each name in the XML: a dictionary, or a function that is given the name. It is
            called with a `RibbonControl` and, for some controls, what the person has set. Pictures are PIL images, the
            bytes of a picture file, or the name of one of the host's own. An async function runs in the add-in's event
            loop and can't return a value.

        connect: bool
            Show it at once (the default).
    """

    def __init__(self, name=None, ribbon=None, funcmap=None, connect=True):
        self._file = sys._getframe(1).f_code.co_filename
        self._name = name or Path(self._file).stem
        self._text = ribbon
        self._functions = funcmap
        self._place = None
        if connect:
            self.connect()

    def connect(self):
        def work():
            if self._place:
                return
            # The XLL whose macro or loading this is.
            xll = _owners.setdefault(self._file, core._ribbon_xll())
            ribbon = _Ribbon(self._text, self._functions or {}) if self._text else None
            self._place = (xll, ribbon)
            weakref.finalize(self, _taken, xll, ribbon)
            if ribbon:
                _shown.setdefault(xll, []).append(ribbon)
                _change(xll)
        return _on_host_thread(work)

    def disconnect(self):
        def work():
            if self._place:
                _taken(*self._place)
                self._place = None
        return _on_host_thread(work)

    def invalidate(self, id=""):
        """Ask the functions of this control again, or of all controls without an id."""
        def work():
            xll, ribbon = self._connected()
            if ribbon:
                ribbon.forget(id)
                _change(xll)
        return _on_host_thread(work)

    def activate(self, id):
        """The person chooses the tab here, so this returns False."""
        def work():
            self._connected()
            return False
        return _on_host_thread(work)

    def _connected(self):
        if not self._place:
            raise RuntimeError("Addin disconnected")
        return self._place

    def attach_pane(self, *args, **kwargs):
        TaskPaneFrame()

    def attach_pane_async(self, *args, **kwargs):
        TaskPaneFrame()

    def create_task_pane(self, *args, **kwargs):
        TaskPaneFrame()

    def _create_task_pane_frame(self, *args, **kwargs):
        TaskPaneFrame()

    @property
    def name(self):
        """The name of the add-in"""
        return self._name

    @property
    def connected(self):
        """True if the ribbon is shown"""
        return self._place is not None


def _taken(xll, ribbon):
    """The object is gone, as when its file is loaded again, or disconnected."""
    if ribbon in _shown.get(xll, []):
        _shown[xll].remove(ribbon)
        _change(xll)
