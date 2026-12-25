"""Worksheet functions and a command in Python. Prices.xll, a copy of xlOil.xll beside this file, loads it."""
import asyncio

import xloil as xlo


@xlo.func(help="The price with tax", args={"price": "The price without tax", "rate": "The tax, 0.15 unless given"})
def WITH_TAX(price: float, rate: float = 0.15) -> float:
    return price * (1 + rate)


@xlo.func(help="Each column of numbers in ascending order")
def SORTED_COLUMNS(table: xlo.Array(float)):
    table = table.copy()
    table.sort(axis=0)
    return table


@xlo.func(help="Counts to three, one number each tenth of a second")
async def COUNT_TO_THREE():
    for number in (1, 2, 3):
        yield number
        await asyncio.sleep(0.1)


@xlo.func(command=True, help="Writes a price list on the active sheet")
def PriceList():
    sheet = xlo.active_worksheet()
    sheet["A1:B2"] = [["Item", "Price"], ["Tea", 2.5]]
    sheet["C2"] = "=WITH_TAX(B2)"
