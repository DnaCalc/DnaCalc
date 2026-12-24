"""Worksheet functions in Python. MyFunctions.xll beside this file loads it."""
import numpy as np
import xloil as xlo


@xlo.func(help="The mean of the numbers without the highest and the lowest share of them")
def TRIMMED(numbers: xlo.Array(float), share: float = 0.1) -> float:
    ordered = np.sort(numbers, axis=None)
    cut = int(len(ordered) * share)
    return float(ordered[cut:len(ordered) - cut].mean())


@xlo.func(help="The table with each column divided by its largest number")
def SCALED(table: xlo.Array(float)):
    return table / table.max(axis=0)


@xlo.func
def GREET(name: str, greeting: str = "Hello") -> str:
    return f"{greeting}, {name}!"
