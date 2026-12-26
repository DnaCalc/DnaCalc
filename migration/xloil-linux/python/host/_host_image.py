"""
Pictures that belong to a cell, on Linux: `xloil.insert_cell_image`, which `xloil.matplotlib` and `xloil.pillow` call. On Windows PyCOM.cpp puts
the picture on the sheet while the function runs. Here a function can't change the workbook, so the picture follows as
soon as the calculation has ended.
"""
import os
import tempfile

import xloil_core as core

from .logging import log_except


def insert_cell_image(writer, size=None, pos=None, origin=None, compress=True):
    """Put the picture that `writer` writes to a file on the caller's sheet. The answer is the picture's name."""
    if isinstance(size, str):
        size = size.lower()
        if size not in ("cell", "img"):
            raise ValueError("Size argument is invalid")
    elif size is not None:
        width, height = size
        size = float(width), float(height)
    x, y = (0.0, 0.0) if pos is None else (float(pos[0]), float(pos[1]))
    origin = (origin or "top").lower()
    if origin not in ("top", "sheet", "bottom"):
        raise ValueError(f"Coord argument '{origin}' is invalid. Should be {{top, sheet, bottom}}")

    caller = core.Caller()
    book, sheet = caller.workbook, caller.sheet_name
    if sheet is None:
        raise ValueError("insert_cell_image: the caller is not a cell")
    address = caller.address().rpartition("!")[2]
    name = "XLOIMG_" + address

    handle, path = tempfile.mkstemp(prefix="xloil-", suffix=".png")
    os.close(handle)
    try:
        writer(path)
    except BaseException:
        os.remove(path)
        raise

    def place():
        try:
            books = core.app().to_com().Workbooks
            if book not in [each.Name for each in books]:
                return  # closed before the calculation ended
            its_sheet = books(book).Worksheets(sheet)
            cell, shapes = its_sheet.Range(address), its_sheet.Shapes
            if name in [each.Name for each in shapes]:
                shapes(name).Delete()
            left, top = x, y
            if origin != "sheet":
                left, top = left + cell.Left, top + cell.Top
            if origin == "bottom":
                left, top = left + cell.Width, top + cell.Height
            # -1 is the picture's own size.
            width, height = (cell.Width, cell.Height) if size == "cell" else (-1, -1) if size in (None, "img") else size
            # msoFalse: no link. msoTrue: the picture is kept in the workbook. msoPictureCompressTrue is 1, False is 0.
            shapes.AddPicture2(path, 0, -1, left, top, width, height, int(bool(compress))).Name = name
        except Exception:
            log_except(f"The picture {name} could not be put on the sheet")
        finally:
            os.remove(path)

    core.excel_callback(place)  # it waits while a cell calculates
    return name
