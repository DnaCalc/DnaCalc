# Functions of one workbook: they are tried with every kind of argument by xloils_functions_of_one_workbook in
# apps/dnacalc/tests/cli.rs.
import numpy as np
import xloil as xlo


@xlo.func
def addUp(cells, more: float = 0.0):
    return float(np.sum(cells)) + more


@xlo.func
def greet(name: str):
    return "Hello " + name


@xlo.func
def grid(rows: int):
    return np.arange(rows * 2.0).reshape(rows, 2)


@xlo.func
def where(cells: xlo.Range):
    return cells.to_com().Address


@xlo.func
def firstCell(cells: xlo.Range):
    """Reads through the Application's objects, not through its argument."""
    return str(xlo.app().to_com().Range(cells.to_com().Address).Cells(1, 1).Value)


@xlo.func
def fails():
    raise ValueError("no good")


@xlo.func(command=True)
def fillCells():
    excel = xlo.app().to_com()
    excel.Range("AB1").Value = 7
    excel.Range("AB2:AC2").Value = 2.5
    excel.Range("AC1").Value = 1
    formulas = ["=addUp(AB1:AC2)", "=addUp(AB1,40)", '=greet("Zo\u00eb")', "=SUM(grid(3))", "=where(AB1:AC2)", "=firstCell(AB1:AC2)",
                '=IF(ISNUMBER(SEARCH("no good",fails())),"no good","?")']
    for row, formula in enumerate(formulas, 1):
        excel.Range(f"Z{row}").Formula = formula
    try:
        components = excel.ActiveWorkbook.VBProject.VBComponents
        excel.Range("Z8").Value = components.Item(components.Count).Name
    except Exception:
        excel.Range("Z8").Value = "no access"
