"""Functions that answer later or keep changing, and a command. LiveFunctions.xll beside this file loads it."""
import asyncio
import threading

import xloil as xlo
import xloil.rtd


@xlo.func(help="Twice the number, after a wait that keeps the workbook usable")
async def TWICE_LATER(number: float, seconds: float = 0.1):
    await asyncio.sleep(seconds)
    return number * 2


@xlo.func(help="Counts up to the number, one step at a time")
async def COUNT_TO(number: int):
    for step in range(1, number + 1):
        yield step
        await asyncio.sleep(0.05)


# Cells that ask for the same topic share one task.
_server = xlo.RtdServer()


@xlo.func(help="The number of steps so far of a clock that all its cells share")
def SHARED_CLOCK(name: str):
    async def ticks():
        for step in range(1, 4):
            await asyncio.sleep(0.05)
            yield f"{name} {step}"
    return xloil.rtd.subscribe(_server, name, ticks)


@xlo.func(help="The address of the cell that has the formula", macro=True)
def WHERE_AM_I():
    return str(xlo.Caller())


@xlo.func(command=True, help="Writes a small table and a formula on a new sheet")
def FillSheet():
    book = xlo.active_workbook()
    sheet = book.add("Report")
    sheet["A1:B3"] = [["Item", "Price"], ["Tea", 2.5], ["Coffee", 4]]
    sheet["B4"] = "=SUM(B2:B3)"
    sheet["A5"] = ", ".join(each.name for each in book.worksheets)

    # Another thread can't use Excel's objects itself. It hands the work over.
    def later():
        sheet["A6"] = "from another thread"
    threading.Thread(target=lambda: xlo.excel_callback(later)).start()


def _changed(sheet_name, cells):
    if sheet_name == "Report" and cells.bounds[:2] == (1, 1):  # B2
        cells.offset(0, 1).value = "changed"


xlo.event.SheetChange += _changed
