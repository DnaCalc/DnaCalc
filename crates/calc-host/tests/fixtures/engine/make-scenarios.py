#!/usr/bin/env python3
"""Writes the generated engine cases' scenario.json files (bead dc-h97ny; README.md states the format).

    py -3 make-scenarios.py [<out dir>] [<case>...]

Each case is a workbook spec and a step script. The values are drawn from a generator seeded by
the case name, so a run rewrites the same files. A case whose scenario.json changes needs a new
book.xlsx and excel.json (delete them and run tools/excel-session/scenario-job.ps1).
"""
import json
import os
import random
import sys

CASES = {}


def col(n):
    text = ""
    while n > 0:
        n, rem = divmod(n - 1, 26)
        text = chr(65 + rem) + text
    return text


def case(name, shape, description, sheets, steps, names=None, change_only=None, iteration=None, xll=None):
    workbook = {"sheets": sheets}
    if names:
        workbook["names"] = [{"name": n, "refers_to": r} for n, r in names]
    if iteration:
        workbook["iteration"] = iteration
    doc = {"format": "dnacalc-engine-scenario/1", "case": name, "shape": shape, "description": description}
    if change_only:
        doc["change_only_sheets"] = change_only
    if xll:
        doc["xll"] = xll
    doc["workbook"] = workbook
    doc["steps"] = steps
    CASES[name] = doc


def column_cells(letter, first, values):
    return {f"{letter}{first + i}": v for i, v in enumerate(values)}


def formulas(letter, first, items):
    return {f"{letter}{first + i}": f for i, f in enumerate(items)}


def vary(rng, sheet, domains, rounds):
    """Steps that set each input cell to a new value of its domain, `rounds` times over."""
    steps = []
    for _ in range(rounds):
        for cell, draw in domains.items():
            steps.append(["set", f"{sheet}!{cell}", draw(rng)])
    return steps


def uni(lo, hi, digits=None):
    def draw(rng):
        value = rng.uniform(lo, hi)
        # At most 12 significant digits, so that every JSON reader parses the same double.
        return round(value, digits) if digits is not None else float(f"{value:.12g}")
    return draw


def integer(lo, hi):
    return lambda rng: rng.randint(lo, hi)


def pick(*values):
    return lambda rng: rng.choice(values)


# --- dependency shapes ------------------------------------------------------------------------------

def chain_long():
    cells = {"A1": 1, "B1": "=A1200/3", "C1": "=SUM(A1:A1200)", "C2": "=B400", "C3": "=AVERAGE(B1:B400)",
             "C4": "=COUNT(A:A)", "C5": "=MAX(B:B)", "C6": "=A1200-A1", "C7": "=MIN(A1:A1200)+MAX(A1:A1200)"}
    fill = [["A2:A1200", "=A1+1"], ["B2:B400", "=B1*0.5+A2"]]
    steps = [
        ["set", "C!A1", 5], ["set", "C!A1", -2.5], ["set", "C!A600", 1000], ["formula", "C!A600", "=A599+1"],
        ["set", "C!A1", "x"], ["set", "C!A1", None], ["set", "C!A1", {"e": "#N/A"}], ["set", "C!A1", 0.1],
        ["formula", "C!A2", "=A1*2"], ["formula", "C!B1", "=A1200/4"],
        ["calc-mode", "manual"], ["set", "C!A1", 7], ["calculate"], ["set", "C!A1", 8], ["calculate-full"],
        ["set", "C!A1", 9], ["calc-mode", "automatic"],
        ["insert-rows", "C", 3, 2], ["set", "C!A1", 10], ["delete-rows", "C", 3, 2], ["delete-rows", "C", 10, 5],
        ["set", "C!A1", 11],
    ]
    case("chain-long", ["chain"], "A 1200-cell chain feeding a 400-cell chain and aggregates; the head is edited "
         "(number, text, blank, error), the chain is cut and restored, rows are inserted and deleted through it.",
         [{"name": "C", "cells": cells, "fill": fill}], steps)


def diamond_fan():
    cells = {"A1": 3, "A2": 4,
             "C1": "=SUM(B1:B200)", "C2": "=SUMPRODUCT(B1:B200,B1:B200)", "C3": "=AVERAGE(B1:B200)", "C4": "=MAX(B1:B200)-MIN(B1:B200)",
             "D1": "=A1+A2", "E1": "=D1*2", "F1": "=D1*3", "G1": "=E1+F1", "G2": "=G1-E1-F1",
             "H1": "=A1", "I1": "=A2",
             "K1": 1, "K2": 1, "K3": 1, "K4": 1, "K5": 1, "K6": 1, "K7": 1, "K8": 1, "K9": 1, "K10": 1,
             "L1": "=A1", "M1": "=A1", "N1": "=A1", "O1": "=A1", "P1": "=A1", "Q1": "=A1", "R1": "=A1", "S1": "=A1", "T1": "=A1",
             "U1": "=SUM(L2:T10)", "U2": "=T10"}
    fill = [["B1:B200", "=$A$1*ROW()+$A$2"], ["H2:H40", "=H1+I1"], ["I2:I40", "=H1-I1"], ["L2:T10", "=K2+L1"]]
    steps = [
        ["set", "D!A1", 5], ["set", "D!A2", -1.5], ["set", "D!A1", 0], ["set", "D!A1", "t"], ["set", "D!A1", None],
        ["set", "D!A1", {"e": "#DIV/0!"}], ["set", "D!A1", 2],
        ["formula", "D!D1", "=A1*A2"], ["set", "D!E1", 10], ["formula", "D!E1", "=D1*2"],
        ["set", "D!K5", 3], ["formula", "D!N5", "=M5*N4"], ["set", "D!B100", 0], ["formula", "D!B100", "=$A$1*ROW()+$A$2"],
        ["clear", "D!B50:B60"], ["fill-down", "D!B49:B60"], ["set", "D!A2", 4],
    ]
    case("diamond-fan", ["diamond", "fan-in", "fan-out"], "Fan-out of one input to 200 cells, fan-in over them, a diamond, "
         "a doubling lattice and a Pascal lattice; inputs and formulas are edited, a block is cleared and refilled.",
         [{"name": "D", "cells": cells, "fill": fill}], steps)


def cross_sheet():
    sheets = [
        {"name": "Alpha", "cells": {"A1": 2, "A2": 3, "A3": 4, "B1": "=Omega!A1*2", "C1": "=SUM(Beta:Delta!A1)", "E1": "=SUM(Gamma!D1:D20)", "F1": "=Beta!B1+Delta!A1"}},
        {"name": "Beta", "cells": {"A1": "=Alpha!A1+1", "A2": 10, "A3": 11, "B1": "=Alpha!B1+Omega!A1"}},
        {"name": "Gamma", "cells": {"A1": "=Beta!A1*2", "A2": 20, "A3": 21}, "fill": [["D1:D20", "=Alpha!$A$1*ROW()"]]},
        {"name": "Delta", "cells": {"A1": "=Gamma!A1-Alpha!A1", "A2": 30, "A3": 31}},
        {"name": "Omega", "cells": {"A1": "=Delta!A1+Beta!A1", "A2": 40, "A3": 41, "C1": "=AVERAGE(Alpha:Omega!A1:A3)", "C2": "=COUNT(Alpha:Omega!A:A)",
                                  "C3": "=Alpha!E1+Alpha!C1", "C4": "=MAX(Beta:Delta!A2:A3)"}},
    ]
    steps = [
        ["set", "Alpha!A1", 5], ["set", "Gamma!A2", 99], ["rename-sheet", "Gamma", "Mid"], ["set", "Alpha!A1", 6],
        ["add-sheet", "X", 3], ["set", "X!A1", 100], ["set", "X!A2", 200], ["move-sheet", "X", 1], ["set", "X!A1", 150],
        ["move-sheet", "X", 3], ["formula", "Beta!A1", "=Alpha!A1+Alpha!A2"], ["set", "Alpha!A2", 7],
        ["delete-sheet", "X"], ["set", "Alpha!A1", 8], ["move-sheet", "Omega", 1], ["set", "Delta!A2", 300],
        ["delete-sheet", "Beta"], ["set", "Alpha!A1", 9],
    ]
    case("cross-sheet", ["cross-sheet", "3d"], "Chains through five sheets in both directions and 3-D references; a sheet "
         "is renamed, one is added inside the 3-D range, sheets are moved and deleted.", sheets, steps)


def names():
    cells = {"A1": 2, "A2": 10, "A3": 20, "A4": 30, "A5": 40,
             "B1": "=Rate*10", "B2": "=SUM(Base)", "B3": "=K+1", "B4": "=Twice(A3)", "B5": "=Scaled(A4)", "B6": "=Tot",
             "B7": "=LetN", "B8": "=Twice(Scaled(Tot))", "B9": "=SUM(Base)*K", "B10": "=IF(Rate>3,Tot,K)",
             "C1": "=SUM(B1:B10)", "C2": "=Pick(2)", "C3": "=COUNT(Base)+ROWS(Base)"}
    name_list = [("Rate", "=N!$A$1"), ("Base", "=N!$A$2:$A$5"), ("K", "=2.5"), ("Twice", "=LAMBDA(x,x*2)"),
                 ("Scaled", "=LAMBDA(x,x*Rate)"), ("Tot", "=SUM(Base)*Rate"), ("LetN", "=LET(a,N!$A$1,b,N!$A$2,a*b+K)"),
                 ("Pick", "=LAMBDA(i,INDEX(Base,i)+Rate)")]
    steps = [
        ["set", "N!A1", 3], ["name", "K", "=5"], ["name", "Rate", "=N!$A$3"], ["set", "N!A3", 4],
        ["name", "Twice", "=LAMBDA(x,x*3)"], ["rename-name", "K", "Konst"], ["set", "N!A2", 11],
        ["delete-name", "Tot"], ["name", "Tot", "=SUM(Base)"], ["insert-rows", "N", 1, 1], ["set", "N!A4", 5],
        ["name", "Base", "=N!$A$3:$A$4"], ["name", "LetN", "=LET(a,N!$A$2,a*a)"], ["delete-name", "Pick"],
        ["name", "Rate", "=7"], ["set", "N!A2", 1],
    ]
    case("names", ["names", "lambda"], "Chains through defined names: a cell, a range, a constant, formulas, LET and "
         "LAMBDA names; names are redefined, renamed, deleted and added again.", [{"name": "N", "cells": cells}], steps, names=name_list)


def tables():
    rows = [("a", 2, 10.5), ("b", 3, 20.25), ("c", 5, 7), ("a", 1, 99.9), ("b", 4, 0.5), ("c", 6, 12), ("a", 7, 3.75)]
    cells = {"A1": "Item", "B1": "Qty", "C1": "Price", "D1": "Total"}
    for i, (item, qty, price) in enumerate(rows):
        cells[f"A{i + 2}"] = item
        cells[f"B{i + 2}"] = qty
        cells[f"C{i + 2}"] = price
    cells.update({"F1": "=SUM(Sales[Total])", "F2": "=AVERAGE(Sales[Price])", "F3": "=SUMIFS(Sales[Total],Sales[Item],\"a\")",
                  "F4": "=COUNTA(Sales[Item])", "F5": "=INDEX(Sales[Total],3)", "F6": "=SUM(Sales[[Qty]:[Price]])", "F7": "=ROWS(Sales)",
                  "F8": "=XLOOKUP(\"c\",Sales[Item],Sales[Total])", "F9": "=SUM(Sales[#All])", "F10": "=MAX(Sales[Qty])*MIN(Sales[Price])",
                  "F11": "=SUMPRODUCT(Sales[Qty],Sales[Price])-F1", "F12": "=COUNTIF(Sales[Item],\"b\")"})
    sheets = [{"name": "T", "cells": cells, "fill": [["D2:D8", "=[@Qty]*[@Price]"]], "tables": [{"name": "Sales", "ref": "A1:D8"}]},
              {"name": "U", "cells": {"A1": "=T!F1*2", "A2": "=SUM(Sales[Qty])", "A3": "=Sales[[#Headers],[Qty]]", "A4": "=SUM(T!D:D)"}}]
    steps = [
        ["set", "T!B3", 30], ["set", "T!C5", 1.5], ["set", "T!A4", "a"], ["set", "T!B5", None], ["set", "T!B5", "n/a"], ["set", "T!B5", 6],
        ["set", "T!B2", 100], ["table-resize", "Sales", "T!A1:D11"], ["set", "T!A10", "c"], ["set", "T!B10", 2],
        ["set", "T!C10", 4], ["table-resize", "Sales", "T!A1:D9"], ["set", "T!B9", 3],
        ["sort", "T!A1:D9", 2, "desc", True], ["insert-rows", "T", 4, 1], ["set", "T!A4", "b"], ["delete-rows", "T", 6, 1], ["set", "T!C1", "Cost"],
    ]
    case("tables", ["table", "structured-reference"], "A table with a calculated column and structured references from two "
         "sheets; cells are edited, rows inserted and deleted through the table, it is resized and sorted, a header renamed.", sheets, steps)


def spills():
    cells = {"A1": 4, "A2": 2, "B1": "=SEQUENCE(A1)", "C1": "=B1#*A2", "D1": "=SUM(C1#)", "E1": "=FILTER(B1#,MOD(B1#,2)=0)",
             "F1": "=SORT(C1#,1,-1)", "G1": "=COUNT(E1#)", "H1": "=INDEX(C1#,A2)", "I1": "=TRANSPOSE(B1#)",
             "D2": "=ROWS(B1#)", "D3": "=SUM(F1#)-D1", "D4": "=MAX(I1#)",
             "A30": "=SEQUENCE(2,3,A1,A2)", "A33": "=A30#+1", "E30": "=SUM(A33#)", "E31": "=A30#", "E34": "=TAKE(E31#,1)",
             "A40": "=UNIQUE(MOD(B1#,3))", "C40": "=VSTACK(B1#,C1#)", "E40": "=COUNT(C40#)", "F40": "=@B1#", "G40": "=SUM(B1:B3 B2:B5)"}
    steps = [
        ["set", "S!A1", 6], ["set", "S!A1", 2], ["set", "S!B4", "x"], ["set", "S!A1", 5], ["clear", "S!B4"],
        ["set", "S!A1", 0], ["set", "S!A1", 3], ["set", "S!A2", 3], ["insert-rows", "S", 2, 1], ["delete-rows", "S", 2, 1],
        ["formula", "S!B1", "=SEQUENCE(A1,2)"], ["formula", "S!B1", "=SEQUENCE(A1)"], ["set", "S!E2", 1], ["clear", "S!E2"],
        ["formula", "S!C1", "=B1#+A2"], ["set", "S!A1", 8], ["set", "S!A1", 1], ["set", "S!A1", 4],
        ["set", "S!J1", "blocker"], ["clear", "S!J1"],
    ]
    case("spills", ["spill"], "Spilled arrays feeding spills (A1#), sizes that follow an input, spills blocked and freed, "
         "rows inserted through a spill.", [{"name": "S", "cells": cells}], steps)


def dynamic_refs():
    cells = {}
    cells.update(column_cells("A", 1, [10, 20, 30, 40, 50, 60, 70, 80, 90, 100]))
    cells.update(column_cells("B", 1, list(range(1, 11))))
    cells.update(column_cells("C", 1, [0.5 + i for i in range(10)]))
    cells.update({"E1": 3, "E2": 2, "E3": "B", "E4": "R2"})
    cells.update(formulas("G", 1, [
        "=INDEX(A1:A10,E1)", "=OFFSET(A1,E1,0)", "=SUM(OFFSET(A1,0,0,E1,1))", "=INDIRECT(\"A\"&E1)", "=INDIRECT(E3&E1)",
        "=SUM(INDIRECT(E3&\"1:\"&E3&E1))", "=CHOOSE(E2,A1,B1,C1)", "=SUM(CHOOSE(E2,A1:A10,B1:B10,C1:C10))",
        "=SUM(INDEX(A:A,E2):INDEX(A:A,E1))", "=INDIRECT(E4&\"!A\"&E2)", "=SUM(INDIRECT(\"'\"&E4&\"'!A1:A\"&E1))",
        "=OFFSET(R2!A1,E2,0)", "=INDEX((A1:A10,B1:B10),E1,1,E2)", "=VLOOKUP(E1,B1:C10,2,FALSE)", "=XLOOKUP(E1*10,A1:A10,C1:C10)",
        "=INDEX(A1:C10,E1,E2)", "=COUNT(OFFSET(A1,0,0,E1,E2))", "=ADDRESS(E1,E2)", "=INDIRECT(ADDRESS(E1,E2))",
        "=SUM(A1:INDEX(A1:A10,E1))", "=SUM(OFFSET(INDIRECT(\"A\"&E2),0,0,E1))", "=MATCH(E1*10,A:A,0)",
        "=LOOKUP(E1*10,A1:A10,B1:B10)", "=ROWS(OFFSET(A1,0,0,E1,E2))*COLUMNS(OFFSET(A1,0,0,E1,E2))",
        "=INDEX(B1:B10,MATCH(MAX(A1:A10),A1:A10,0))", "=SUM(INDIRECT(\"R\"&E1&\"C1:R\"&(E1+2)&\"C\"&E2,FALSE))",
    ]))
    cells["H1"] = "=SUM(G1:G17)"
    sheets = [{"name": "R", "cells": cells}, {"name": "R2", "cells": column_cells("A", 1, [7, 8, 9, 10, 11, 12, 13])}]
    steps = [
        ["set", "R!E1", 5], ["set", "R!A5", 55], ["set", "R!A3", 33], ["set", "R!E2", 3], ["set", "R!C1", 9.75],
        ["set", "R!E3", "C"], ["set", "R2!A3", 900], ["set", "R!E4", "R3"], ["rename-sheet", "R2", "R3"], ["set", "R3!A4", 1000],
        ["set", "R!E1", 10], ["set", "R!E1", 11], ["set", "R!E1", 1], ["set", "R!E2", 1], ["insert-rows", "R", 1, 1],
        ["set", "R!E2", 4], ["delete-rows", "R", 1, 1], ["set", "R!E1", 4], ["insert-cols", "R", 2, 1], ["set", "R!F1", 2],
    ]
    case("dynamic-refs", ["index", "offset", "indirect", "choose"], "INDEX, OFFSET, INDIRECT, CHOOSE and lookups whose target "
         "moves with an input; the selector changes, then the newly read cell, the sheet named in a text is renamed, rows and "
         "columns are inserted.", sheets, steps)


def conditional():
    cells = {"A1": 1, "A2": 2}
    cells.update(column_cells("B", 1, [1, 2, 3, 4, 5]))
    cells.update(column_cells("C", 1, [10, 20, 30, 40, 50]))
    cells.update(column_cells("D", 1, [100, 200, 300, 400, 500]))
    cells.update(formulas("E", 1, [
        "=IF(A1>0,SUM(B1:B5),SUM(C1:C5))", "=IFS(A2=1,B1,A2=2,C1,A2=3,D1)", "=SWITCH(A2,1,SUM(B1:B5),2,SUM(C1:C5),SUM(D1:D5))",
        "=CHOOSE(A2,B2,C2,D2)", "=IF(A1>0,B3/B4,C3/C4)", "=IFERROR(B5/C5,D5)", "=IF(A1>0,1,1/0)", "=AND(A1>0,B1>0)",
        "=IF(ISERROR(D1),\"err\",D1*2)", "=SUMIF(B1:B5,\">\"&A2,C1:C5)", "=IFNA(MATCH(A2,B1:B5,0),-1)", "=LET(x,IF(A1>0,B1,C1),x*2)",
        "=IF(A1>0,IF(A2>1,C5,D5),B5)", "=OR(A1>0,1/C4>0)", "=IF(A1,B1:B5,C1:C5)", "=SUM(IF(A1>0,B1:B5,C1:C5))",
        "=XOR(A1>0,A2>1)", "=IF(COUNT(B1:B5)=5,AVERAGE(B1:B5),\"short\")", "=SWITCH(TRUE,A2>2,\"big\",A2>1,\"mid\",\"small\")",
        "=IFS(A1>0,SUM(B1:B5),TRUE,SUM(D1:D5))",
    ]))
    cells["F1"] = "=SUM(E1:E6)"
    cells["G1"] = "=IF(A1>0,F1,E7)"
    steps = [
        ["set", "Q!A1", 0], ["set", "Q!C3", 100], ["set", "Q!B3", 50], ["set", "Q!C4", 0], ["set", "Q!A1", 1], ["set", "Q!A2", 3],
        ["set", "Q!D1", {"e": "#N/A"}], ["set", "Q!A2", 1], ["set", "Q!B1", "txt"], ["set", "Q!B1", 1], ["set", "Q!A2", 5],
        ["set", "Q!A2", 2], ["set", "Q!C5", 0], ["set", "Q!A1", None], ["set", "Q!A1", "yes"], ["set", "Q!A1", True],
        ["set", "Q!D1", 100], ["set", "Q!A1", -1], ["clear", "Q!B2:B4"], ["set", "Q!A1", 1],
    ]
    case("conditional", ["if", "ifs", "switch", "choose"], "IF, IFS, SWITCH and CHOOSE reading different ranges by branch; "
         "the condition flips, the read and the unread branch are edited, errors enter one branch.", [{"name": "Q", "cells": cells}], steps)


def whole_column():
    rng = random.Random("whole-column")
    cells = {}
    for i in range(1, 301):
        cells[f"A{i}"] = rng.randint(1, 100)
        cells[f"B{i}"] = "abc"[i % 3]
        cells[f"C{i}"] = round(rng.uniform(0, 1000), 2)
    x = formulas("A", 1, [
        "=SUM(W!A:A)", "=COUNTIF(W!B:B,\"a\")", "=SUMIF(W!B:B,\"b\",W!C:C)", "=AVERAGEIFS(W!C:C,W!B:B,\"c\",W!A:A,\">50\")",
        "=COUNTA(W!A:C)", "=MAX(W!A:A)", "=SUMPRODUCT((W!A1:A300>50)*W!C1:C300)", "=VLOOKUP(W!A7,W!A:C,3,FALSE)",
        "=MATCH(MAX(W!C:C),W!C:C,0)", "=INDEX(W!A:A,A9)", "=COUNTBLANK(W!A1:C400)", "=SUM(W!1:5)",
        "=LOOKUP(2,1/(W!A1:A300<>\"\"),W!A1:A300)", "=SUBTOTAL(9,W!A:A)", "=AGGREGATE(14,6,W!C:C,2)", "=COUNTIFS(W!A:A,\">20\",W!B:B,\"<>a\")",
        "=SUM(W!A:A,W!C:C)", "=MINIFS(W!C:C,W!B:B,\"a\")", "=MAXIFS(W!C:C,W!A:A,\"<10\")", "=ROWS(W!A:A)+COLUMNS(W!1:1)",
        "=SUM(W!A1:A1000)", "=AVERAGE(W!C:C)", "=MEDIAN(W!A:A)", "=LARGE(W!C:C,5)", "=XMATCH(W!A300,W!A:A,0,-1)",
    ])
    steps = [
        ["set", "W!A10", 1000], ["set", "W!A5000", 1000000], ["set", "W!B5000", "a"], ["set", "W!C5000", 1.5], ["clear", "W!A5000:C5000"],
        ["insert-rows", "W", 1, 3], ["set", "W!A2", 77], ["delete-rows", "W", 100, 50], ["set", "W!C2", "text"],
        ["sort", "W!A4:C253", 1, "desc", False], ["set", "W!A4", 0], ["insert-cols", "W", 2, 1], ["set", "W!B5", 9],
        ["delete-cols", "W", 2, 1], ["set", "W!A300", 5], ["clear", "W!A1:C3"],
    ]
    case("whole-column", ["whole-column", "large-range"], "Whole-column, whole-row and large-range references read from another "
         "sheet; cells are edited inside and far below the data, rows and columns inserted and deleted, the data sorted.",
         [{"name": "W", "cells": cells}, {"name": "X", "cells": x}], steps)


def manual_calc():
    sheets = [
        {"name": "M1", "cells": {"A1": 1, "B1": "=A1*2", "C1": "=B1+1", "D1": "=SUM(A1:C1)", "A2": 100, "B2": "=A2+M2!B2"}},
        {"name": "M2", "cells": {"A1": "=M1!C1*10", "B1": "=A1+M1!A1", "A2": 5, "B2": "=A2+1", "C2": "=B2*2", "A3": "=M3!A1+1"}},
        {"name": "M3", "cells": {"A1": "=M2!B1+M1!D1", "A2": "=A1*2", "A3": "=SUM(M1!A1:D1,M2!A1:B1)"}},
    ]
    steps = [
        ["calc-mode", "manual"], ["set", "M1!A1", 5], ["calculate-sheet", "M2"], ["calculate"], ["set", "M1!A1", 6],
        ["calculate-sheet", "M1"], ["calculate-sheet", "M3"], ["calculate-sheet", "M2"], ["calculate"],
        ["set", "M2!A2", 9], ["calculate-range", "M2!C2"], ["calculate-range", "M2!B2"], ["calculate-range", "M2!C2"], ["calculate"],
        ["set", "M1!A1", 7], ["calculate-range", "M3!A1:A3"], ["calculate-full"], ["set", "M1!A1", 8], ["calculate-rebuild"],
        ["set", "M1!A1", 9], ["formula", "M1!B1", "=A1*3"], ["calculate"], ["formula", "M3!A2", "=A1*3"], ["set", "M1!A1", 10],
        ["calc-mode", "automatic"], ["set", "M1!A1", 11], ["calc-mode", "manual"], ["set", "M1!A2", 200], ["insert-rows", "M1", 1, 1],
        ["calculate"], ["set", "M1!A2", 12], ["rename-sheet", "M2", "Mid"], ["calculate"], ["calc-mode", "automatic"],
    ]
    case("manual-calc", ["manual", "calculate"], "Three sheets in a chain under manual calculation: edits, then sheet Calculate, "
         "Range.Calculate, Calculate, CalculateFull and CalculateFullRebuild in several orders; formula edits and a row insert "
         "while manual.", sheets, steps)


def iteration():
    cells = {"A1": "=A1+1", "B1": "=B2+1", "B2": "=B1+1", "C1": "=(C2+D1)/2", "C2": "=C1*0.5", "D1": 10,
             "E1": 100, "E2": "=E1-E3", "E3": "=E2*0.3", "G1": 1, "F1": "=IF(G1=0,0,F1+G1)", "H1": "=A1*2", "H2": "=E2+E3", "H3": "=C1+C2"}
    steps = [
        ["set", "I!D1", 20], ["calculate"], ["calculate"], ["max-iterations", 1], ["calculate"], ["set", "I!G1", 5],
        ["set", "I!E1", 200], ["max-iterations", 100], ["set", "I!E1", 300], ["calculate"], ["iteration", False],
        ["calculate"], ["set", "I!E1", 400], ["max-iterations", 5], ["max-change", 0.5], ["iteration", True], ["set", "I!D1", 30],
        ["calculate-full"], ["formula", "I!A1", "=A1+2"], ["calculate"], ["set", "I!G1", 0], ["calculate"], ["calculate-rebuild"],
        ["formula", "I!J1", "=E2+E3"], ["formula", "I!D3", "=E2+E3"], ["set", "I!E1", 500],
    ]
    case("iteration", ["circular", "iteration"], "Circular chains under iteration: a counter, a two-cell loop, a converging loop, "
         "a circular tax and an accumulator; inputs are edited, iteration limits changed and iteration switched off and on.",
         [{"name": "I", "cells": cells}], steps, iteration=[True, 10, 0.001])


def volatile():
    sheets = [
        {"name": "In", "cells": {"A1": 1, "B1": "=A1+1", "A2": "=OFFSET(A1,0,0)*3", "A3": "=INDIRECT(\"A1\")+5", "A4": "=CELL(\"row\",A1)",
                                  "A5": "=INFO(\"recalc\")", "A6": "=CELL(\"address\",B1)", "A7": "=ROWS(INDIRECT(\"A1:A\"&A1+2))",
                                  "A8": "=CELL(\"contents\",A1)", "A9": "=CELL(\"type\",A1)", "A10": "=CELL(\"col\",B1)", "A11": "=SHEETS()",
                                  "A12": "=SHEET()", "A13": "=CELL(\"row\")", "A14": "=ISFORMULA(B1)", "A15": "=FORMULATEXT(B1)",
                                  "A16": "=SUM(OFFSET(B1,0,0,1,1),A1)", "A17": "=AREAS(A1:B2)", "A18": "=COLUMN()+ROW()"}},
        {"name": "Rand", "cells": {"A1": "=RAND()", "A2": "=NOW()", "A3": "=RANDBETWEEN(1,1000000000)", "A4": "=A1*2", "A5": "=RANDARRAY(2,2)",
                                    "A8": "=TODAY()", "B1": "=In!A1+RAND()", "C1": "=In!A1*2", "C2": "=A4+1", "C3": "=SUM(A5#)", "C4": "=In!B1+0*RAND()"}},
        {"name": "Rand2", "cells": {"A1": "=RAND()", "A2": "=In!B1+RAND()", "A3": "=A1+Rand!A1", "A4": "=In!A1"}},
    ]
    steps = [
        ["set", "In!A1", 2], ["set", "In!C5", 1], ["calc-mode", "manual"], ["set", "In!A1", 3], ["calculate-sheet", "Rand2"],
        ["calculate-range", "Rand!A1"], ["calculate-range", "Rand!A4"], ["calculate"], ["calculate"], ["calculate-full"],
        ["calculate-sheet", "In"], ["calc-mode", "automatic"], ["add-sheet", "Z", None], ["rename-sheet", "Z", "ZZ"],
        ["insert-rows", "In", 1, 1], ["set", "ZZ!A1", 5], ["delete-sheet", "ZZ"], ["formula", "Rand!C1", "=In!A2*3"],
        ["set", "In!A2", 4], ["name", "Vol", "=RAND()"], ["formula", "In!D1", "=1+2"],
    ]
    case("volatile", ["volatile"], "RAND, NOW, RANDBETWEEN, RANDARRAY and their dependents on change-only sheets, OFFSET, INDIRECT, "
         "CELL and INFO with fixed values on a compared sheet; edits and the Calculate kinds show what is recalculated.",
         sheets, steps, change_only=["Rand", "Rand2"])


def data_table_authored():
    cells = {"A1": 0.05, "A2": 10, "A3": 1000, "B1": "=A3*(1+A1)^A2", "D1": "=B1", "C2": 0.01, "C3": 0.02, "C4": 0.03, "C5": 0.04, "C6": 0.05}
    steps = [["data-table", "DT!C1:D6", None, "DT!A1"], ["set", "DT!A3", 2000], ["set", "DT!C3", 0.1],
             ["calc-mode", "manual"], ["set", "DT!A3", 500], ["calculate"], ["calc-mode", "automatic"]]
    case("data-table-authored", ["data-table"], "A one-variable data table made by a step (Range.Table), then edits of its "
         "inputs under automatic and manual calculation.", [{"name": "DT", "cells": cells}], steps)


def data_table():
    cells = {"A1": 0.05, "A2": 10, "A3": 1000, "B1": "=A3*(1+A1)^A2", "D1": "=B1",
             "C2": 0.01, "C3": 0.02, "C4": 0.03, "C5": 0.04, "C6": 0.05,
             "F1": "=B1", "G1": 5, "H1": 10, "I1": 15, "J1": 20, "F2": 0.02, "F3": 0.04, "F4": 0.06, "F5": 0.08,
             "L1": "=SUM(D2:D6)", "L2": "=SUM(G2:J5)", "L3": "=D3*2", "L4": "=B1+A1"}
    sheet = {"name": "DT", "cells": cells, "data_tables": [["C1:D6", None, "A1"], ["F1:J5", "A2", "A1"]]}
    steps = [
        ["set", "DT!A3", 2000], ["set", "DT!C3", 0.1], ["set", "DT!G1", 7], ["set", "DT!A1", 0.07],
        ["calc-mode", "manual"], ["set", "DT!A3", 500], ["calculate"], ["set", "DT!F3", 0.05], ["calculate-sheet", "DT"],
        ["set", "DT!A2", 12], ["calculate-full"], ["calc-mode", "automatic"], ["formula", "DT!B1", "=A3*(1+A1*A2)"],
        ["insert-rows", "DT", 1, 1], ["set", "DT!A4", 3000], ["set", "DT!C5", 0.5],
    ]
    case("data-table", ["data-table"], "A one-variable and a two-variable data table (TABLE) saved in the workbook; their inputs, "
         "axis values and the model formula are edited under automatic and manual calculation.", [sheet], steps)


def structure_refs():
    p = {}
    p.update(column_cells("A", 1, list(range(1, 11))))
    p.update(column_cells("B", 1, [10 * i for i in range(1, 11)]))
    p.update({"E1": "=SUM(D1:D10)", "E2": "=SUM(A$1:A5)", "E3": "=A10-A1", "E4": "=SUM(A1:A10)/COUNT(A1:A10)"})
    q = formulas("A", 1, [
        "=P!A5", "=P!$A$5", "=SUM(P!A1:A10)", "=SUM(P!A3:A7)", "=SUM(P!$A$3:$A$7)", "=P!A1+P!A10", "=SUM(P!A:A)", "=SUM(P!3:7)",
        "=SUM(P!A1:B10)", "=INDEX(P!A1:A10,5)", "=ROWS(P!A1:A10)", "=COLUMNS(P!A1:B10)", "=SUM(P!B1:B10)", "=P!B5*2", "=SUM(P!A5:B5)",
        "=COUNT(P!A1:A10)", "=SUM(P!A1:A3,P!A8:A10)", "=AVERAGE(P!A4:A6)", "=P!A7", "=SUM(P!A6:A8)", "=IFNA(VLOOKUP(5,P!A1:B10,2,FALSE),-1)",
        "=SUMPRODUCT(P!A1:A10,P!B1:B10)", "=MAX(P!A2:A9)", "=SUM(Mid)", "=Cell7", "=P!E1+P!E2", "=SUM(P!A1:A10 P!A5:B6)",
        "=ROW(P!A5)+COLUMN(P!B5)", "=CELL(\"address\",P!B7)", "=FORMULATEXT(A1)",
    ])
    steps = [
        ["insert-rows", "P", 5, 2], ["set", "P!A5", 100], ["insert-rows", "P", 1, 1], ["delete-rows", "P", 4, 1],
        ["insert-rows", "P", 14, 1], ["set", "P!A14", 7], ["delete-rows", "P", 8, 3], ["insert-cols", "P", 1, 1],
        ["set", "P!B2", 50], ["insert-cols", "P", 3, 2], ["set", "P!C3", 1], ["delete-cols", "P", 3, 2],
        ["delete-cols", "P", 3, 1], ["insert-rows", "Q", 3, 2], ["delete-rows", "Q", 1, 1], ["delete-rows", "P", 2, 3],
        ["set", "P!B2", 5], ["delete-rows", "P", 1, 20], ["set", "P!B1", 5], ["set", "P!B2", 6],
    ]
    case("structure-refs", ["insert-delete", "cross-sheet", "names"], "References of every form to a block on another sheet "
         "(relative, absolute, ranges, whole rows and columns, intersections, names); rows and columns are inserted and deleted in, "
         "at the edge of and across the block until it is gone.",
         [{"name": "P", "cells": p, "fill": [["D1:D10", "=A1+B1"]]}, {"name": "Q", "cells": q}], steps,
         names=[("Mid", "=P!$A$4:$A$6"), ("Cell7", "=P!$A$7")])


def fill_sort_copy():
    rng = random.Random("fill-sort-copy")
    cells = {}
    for i in range(1, 13):
        cells[f"A{i}"] = rng.randint(1, 50)
        cells[f"B{i}"] = round(rng.uniform(1, 100), 2)
        cells[f"C{i}"] = "".join(rng.choice("abcdefgh") for _ in range(3))
    cells.update({"F1": "=SUM(D1:D12)", "F2": "=INDEX(A1:A12,3)", "F3": "=VLOOKUP(MAX(A1:A12),A1:D12,4,FALSE)", "F4": "=D3+D4",
                  "F5": "=SUM(E1:E12)", "F6": "=MATCH(MIN(B1:B12),B1:B12,0)", "F7": "=C1&C12"})
    fill = [["D1:D12", "=A1*B1"], ["E1:E12", "=D1+$B$1"]]
    steps = [
        ["sort", "K!A1:E12", 1, "asc", False], ["sort", "K!A1:E12", 2, "desc", False], ["set", "K!A1", 99],
        ["fill-down", "K!D1:D12"], ["formula", "K!H1", "=A1+1"], ["fill-down", "K!H1:H12"], ["fill-right", "K!H1:K1"],
        ["copy", "K!D1:E3", "K!M1"], ["copy", "K!A1:B3", "K!A20"], ["copy", "K!F1", "K!F10"], ["sort", "K!A1:C12", 3, "asc", False],
        ["set", "K!B5", 1000], ["sort", "K!A1:E12", 1, "desc", False], ["clear", "K!D5:E6"], ["fill-down", "K!D4:E6"],
        ["copy", "K!H1:H12", "K!N1"], ["set", "K!A2", 3], ["sort", "K!A20:B22", 2, "asc", False],
    ]
    case("fill-sort-copy", ["sort", "fill", "copy"], "Rows with formulas are sorted on different keys, formulas are filled down and "
         "right and copied to other places, with aggregates and lookups reading the block.", [{"name": "K", "cells": cells, "fill": fill}], steps)


def edit_types():
    cells = {"E1": "=SUM(A1:A30)", "E2": "=COUNT(A1:A30)", "E3": "=COUNTA(A1:A30)", "E4": "=COUNTBLANK(A1:A30)", "E5": "=SUMPRODUCT(--ISTEXT(A1:A30))"}
    fill = [["B1:B30", "=IF(ISNUMBER(A1),A1*2,IF(ISTEXT(A1),LEN(A1),IF(ISLOGICAL(A1),\"L\",IF(ISERROR(A1),\"E\",\"B\"))))"],
            ["C1:C30", "=TYPE(A1)"], ["D1:D30", "=IFERROR(A1&\"\",\"err\")"]]
    typed = ["12", "1.5e3", "50%", "TRUE", "abc", "'123", "=1+1", "0.1", "-7", "(5)", "1 1/2", "12:30", "1,000", ".5", "#N/A",
             "#DIV/0!", "  spaced ", "0x10", "1E3", "2026-03-15", "15 Mar 2026", "3:45 PM", "1:2:3", "true", "1e-5", "#VALUE!", "1e308", "5-", "+5", "-"]
    steps = [["type", f"Y!A{i + 1}", text] for i, text in enumerate(typed)]
    steps += [["type", "Y!A1", "abc"], ["type", "Y!A5", "5"], ["set", "Y!A4", None], ["type", "Y!A16", "16"], ["type", "Y!A2", "=A1&A5"],
              ["type", "Y!A9", ""], ["set", "Y!A10", True], ["type", "Y!A6", "123"], ["type", "Y!A7", "1e309"]]
    case("edit-types", ["entry"], "Entries as typed (numbers, percent, fraction, time, date, logical, error, text forms) into cells "
         "read by type tests and text conversions; then entries that change a cell's type.", [{"name": "Y", "cells": cells, "fill": fill}], steps)


def edit_number_limits():
    cells = {"D1": "=COUNT(A1:A30)", "D2": "=SUMPRODUCT(--ISTEXT(A1:A30))", "D3": "=SUM(A1:A30)"}
    fill = [["B1:B30", "=IF(ISNUMBER(A1),A1*1,IF(ISTEXT(A1),\"t:\"&A1,\"blank\"))"]]
    typed = ["9.99999999999999e307", "-9.99999999999999e307", "1e307", "1e-307", "1e15", "1e16", "0.000001", "1e308", "1.0e308", "-1e308",
             "1e-308", "2.225e-308", "-1e-308", "4.9e-324", "1e-320", "1e-310", "1e-309", "9.99999999999999e-308",
             "123456789012345678", "0.1234567890123456789", "1.00000000000000001", "9.999999999999999e307", "123456789.123456789"]
    steps = [["type", f"T!A{i + 1}", text] for i, text in enumerate(typed)]
    case("edit-number-limits", ["entry"], "Numbers typed at the ends of the range and with more than 15 digits: what Excel keeps as a number, "
         "turns into zero, cuts to 15 digits or keeps as text.", [{"name": "T", "cells": cells, "fill": fill}], steps)


def sheet_refs():
    main = formulas("A", 1, ["=Data!A1*2", "=IFERROR(INDIRECT(\"Data!A1\")*2,\"gone\")", "=SUM(Data!A1:A3)", "=DName", "=SHEETS()", "=SHEET(Data!A1)",
                             "=IFERROR(INDIRECT(\"Extra!A1\"),\"none\")", "=COUNTA(Data!A:A)", "=SHEET()", "=IFERROR(SHEET(\"Extra\"),0)",
                             "=SUM(Data:Data!A1)", "=IFERROR(INDIRECT(\"'\"&B1&\"'!A2\"),\"no \"&B1)"])
    main["B1"] = "Data"
    steps = [
        ["add-sheet", "Extra", None], ["set", "Extra!A1", 42], ["set", "Main!B1", "Extra"], ["move-sheet", "Data", 1],
        ["set", "Data!A2", 60], ["add-sheet", "Front", 1], ["delete-sheet", "Extra"], ["delete-sheet", "Front"],
        ["rename-sheet", "Data", "Info"], ["set", "Info!A1", 50], ["rename-sheet", "Info", "Data"],
        ["delete-sheet", "Data"], ["add-sheet", "Data", None], ["set", "Data!A1", 9],
        ["set", "Data!A2", 10], ["set", "Main!B1", "Data"], ["formula", "Main!A1", "=Data!A1*2"], ["name", "DName", "=Data!$A$2"],
    ]
    case("sheet-refs", ["sheet", "indirect", "names"], "Direct, INDIRECT, 3-D and named references to a sheet that is renamed, moved, "
         "deleted and created again under the same name; SHEET and SHEETS.",
         [{"name": "Main", "cells": main}, {"name": "Data", "cells": {"A1": 5, "A2": 6, "A3": 7}}], steps, names=[("DName", "=Data!$A$2")])


def sheet_names():
    sheets = [
        {"name": "Main", "cells": {"A1": "='My Sheet'!A1+1", "A2": "='O''Brien'!A1*2", "A3": "='2024'!A1+'S1'!A1", "A4": "=SUM('My Sheet:2024'!A1)",
                                   "A5": "=INDIRECT(\"'My Sheet'!A1\")", "A6": "=SUM('S1'!A1:A3)", "A7": "='S1'!A1&'O''Brien'!A2",
                                   "A8": "=COUNT('My Sheet:2024'!A:A)", "A9": "=SHEET('2024'!A1)"}},
        {"name": "My Sheet", "cells": {"A1": 1, "A2": 2}},
        {"name": "S1", "cells": {"A1": 10, "A2": 20, "A3": 30}},
        {"name": "O'Brien", "cells": {"A1": 100, "A2": "ob"}},
        {"name": "2024", "cells": {"A1": 1000}},
    ]
    steps = [
        ["set", "My Sheet!A1", 5], ["set", "S1!A1", 11], ["set", "O'Brien!A1", 101], ["set", "2024!A1", 1001],
        ["formula", "Main!B1", "=S1!A2+1"], ["formula", "Main!B2", "='my sheet'!A2*2"], ["formula", "Main!B3", "=SUM(S1!A1:A2)+'2024'!A1"],
        ["move-sheet", "2024", 2], ["set", "2024!A1", 7], ["move-sheet", "2024", 5],
        ["rename-sheet", "My Sheet", "Plain"], ["set", "Plain!A1", 6], ["rename-sheet", "Plain", "Has Space"], ["rename-sheet", "S1", "AB12"],
        ["set", "AB12!A1", 12], ["rename-sheet", "2024", "Y2024"], ["rename-sheet", "O'Brien", "OBrien"], ["set", "Y2024!A1", 8],
    ]
    case("sheet-names", ["sheet", "cross-sheet", "3d"], "Sheets whose names need quotes (a space, an apostrophe, digits, a cell "
         "address) read directly, through a 3-D reference and through INDIRECT; formulas typed without quotes, sheets moved and renamed.",
         sheets, steps)


def legacy_arrays():
    cells = {"A1": 1, "A2": 2, "A3": 3, "A4": 4, "B1": 10, "B2": 20, "B3": 30, "B4": 40, "H1": "=SUM(D1:D4)", "H2": "=D2+E1", "H3": "=SUM(F1:G2)",
             "H4": "=INDEX(D1:D4,A1)", "H5": "=SUM(D1:D4*2)"}
    arrays = [["D1:D4", "=A1:A4*B1:B4"], ["E1", "=SUM(A1:A4*B1:B4)"], ["F1:G2", "=TRANSPOSE(A1:B2)"], ["E3", "=MAX(IF(A1:A4>2,B1:B4))"],
              ["E4:E5", "=A1:A2+H1"]]
    steps = [["set", "L!A1", 5], ["set", "L!B3", 33], ["set", "L!A2", "x"], ["set", "L!A2", 2], ["formula", "L!H2", "=D3+E1"], ["insert-rows", "L", 6, 1],
             ["insert-cols", "L", 3, 1], ["set", "L!A4", None], ["calc-mode", "manual"], ["set", "L!A1", 7], ["calculate-range", "L!E1"], ["calculate"],
             ["calc-mode", "automatic"], ["clear", "L!E4:E5"], ["set", "L!A1", 2], ["insert-rows", "L", 2, 1], ["formula", "L!E3", "=1"], ["clear", "L!E1:E5"],
             ["copy", "L!F1", "L!K1"], ["delete-rows", "L", 3, 1]]
    case("legacy-arrays", ["array"], "Array formulas entered with Ctrl+Shift+Enter over a range and in one cell, read by ordinary formulas; "
         "inputs edited, rows and columns inserted beside them, a row inserted through one, a formula entered into a cell of one and part of one cleared "
         "(Excel refuses to change part of an array), then the whole array cleared.", [{"name": "L", "cells": cells, "arrays": arrays}], steps)


def countblank_blocks():
    ends = [15, 16, 17, 32, 33, 100, 400, 401, 403, 415, 416, 417, 4990, 4999, 5000, 5010]
    x = {}
    for i, n in enumerate(ends):
        x[f"A{i + 1}"] = n
        x[f"B{i + 1}"] = f"=COUNTBLANK(W!A1:C{n})"
        x[f"C{i + 1}"] = f"=3*{n}-COUNTA(W!A1:C{n})"
        x[f"D{i + 1}"] = f"=COUNTIF(W!A1:C{n},\"\")"
        x[f"E{i + 1}"] = f"=COUNTBLANK(W!A{n}:C{n})"
        x[f"F{i + 1}"] = f"=COUNTBLANK(V!A1:C{n})"
    steps = [["calculate-full"], ["set", "W!B402", "t"], ["calculate-full"], ["clear", "W!B402"], ["calculate-full"], ["set", "V!A5000", 1],
             ["calculate-full"], ["clear", "W!A5000"], ["calculate-full"], ["insert-rows", "W", 1, 3], ["calculate-full"]]
    case("countblank-blocks", ["functions", "large-range"], "COUNTBLANK over ranges that end inside, at the edge of and beyond empty 16-row "
         "blocks of a sheet that has a cell far below (W: A1 and A5000) and of one that has none (V), beside the exact counts; cells added "
         "and cleared in a block, each followed by a full calculation.",
         [{"name": "W", "cells": {"A1": 1, "A5000": 1}}, {"name": "V", "cells": {"A1": 1}}, {"name": "X", "cells": x}], steps)


# --- small cases, each one finding or one rule ---------------------------------------------------------

def manual_entry():
    steps = [["calc-mode", "manual"], ["set", "M!A1", 5], ["formula", "M!B1", "=A1*3"], ["formula", "M!E1", "=D1+1"], ["formula", "M!C1", "=B1+10"],
             ["type", "M!F1", "=A1+100"], ["calculate"], ["set", "M!A1", 6], ["formula", "M!D1", "=C1*2"], ["calc-mode", "automatic"]]
    case("manual-entry", ["manual", "chain"], "A formula entered under manual calculation: Excel calculates that cell at once from the "
         "values its precedents hold; what depends on it stays as it was.",
         [{"name": "M", "cells": {"A1": 1, "B1": "=A1*2", "C1": "=B1+1", "D1": "=C1+1"}}], steps)


def missing_sheet():
    steps = [
        ["formula", "S!B1", "=Nope!A1"], ["formula", "S!B2", "=IFERROR(Nope!A1/2,0)"], ["formula", "S!C1", "=B1+1"], ["formula", "S!C2", "=B2+A1"],
        ["fill-right", "S!B2:D2"], ["formula", "S!B3", "=SUM(Nope!A1:A3)+A2"], ["add-sheet", "Nope", None], ["set", "Nope!A1", 5],
        ["calculate-full"], ["formula", "S!B4", "=Nope!A1"], ["formula", "S!B1", "=Nope!A1"], ["delete-sheet", "Nope"], ["set", "S!A1", 3],
    ]
    case("missing-sheet", ["sheet", "reference"], "Formulas entered with a reference to a sheet the workbook does not hold: what Excel keeps and "
         "shows, what reads them, a fill of one, then the sheet added, a formula entered again, and the sheet deleted.",
         [{"name": "S", "cells": {"A1": 1, "A2": 2}}], steps)


def manual_sheets():
    sheets = [
        {"name": "Main", "cells": {"A1": "=Aa!A1+Bb!A1", "A2": "=SUM(Aa:Cc!A1)", "A3": "=INDIRECT(\"Bb!A1\")", "A4": "=SHEETS()",
                                   "A5": "=SUM(Bb!A1:A3)", "A6": "=SHEET(Cc!A1)", "A7": "=COUNT(Aa:Cc!A1:A3)", "A8": "=Cc!A1*2"}},
        {"name": "Aa", "cells": {"A1": 1, "B1": "=Bb!A2+1"}},
        {"name": "Bb", "cells": {"A1": 10, "A2": 20, "A3": 30, "B1": "=A1+A2"}},
        {"name": "Cc", "cells": {"A1": 100, "B1": "=Aa!A1+A1"}},
    ]
    steps = [
        ["calc-mode", "manual"], ["set", "Aa!A1", 2], ["rename-sheet", "Bb", "B b"], ["add-sheet", "Zz", 3], ["set", "Zz!A1", 1000],
        ["calculate"], ["move-sheet", "Zz", 5], ["calculate-sheet", "Main"], ["set", "Cc!A1", 200], ["delete-sheet", "B b"],
        ["formula", "Main!C1", "=Aa!A1+1"], ["calculate"], ["add-sheet", "Bb", 3], ["set", "Bb!A1", 7], ["calculate-range", "Main!A3"],
        ["calculate"], ["delete-sheet", "Zz"], ["set", "Aa!A1", 3], ["rename-sheet", "Cc", "Dd"], ["calculate-full"],
        ["move-sheet", "Main", 4], ["set", "Dd!A1", 300], ["calc-mode", "automatic"],
    ]
    case("manual-sheets", ["manual", "sheet", "3d"], "Sheets renamed, added inside a 3-D reference, moved, deleted and added again under manual "
         "calculation, with stale precedents: which values Excel holds, which formulas it rewrites at once and what each Calculate brings.",
         sheets, steps)


def manual_names():
    cells = {"A1": 1, "A2": 2, "A3": 3, "A4": 4, "A5": 5, "B1": "=Total*2", "B2": "=Rate+A1", "B3": "=SUM(Block)", "B4": "=Twice(A2)",
             "B5": "=A5+Rate", "C1": 0.5, "D1": "=SUM(A1:A5)", "D2": "=A3*10", "D3": "=INDEX(A1:A5,4)", "D4": "=B3+D2"}
    names = [("Total", "=N!$A$1+N!$A$2"), ("Rate", "=N!$C$1"), ("Block", "=N!$A$1:$A$5"), ("Twice", "=LAMBDA(x,x*2)")]
    steps = [
        ["calc-mode", "manual"], ["set", "N!A1", 10], ["name", "Total", "=N!$A$1+N!$A$3"], ["delete-name", "Rate"],
        ["formula", "N!E1", "=Total+1"], ["calculate"], ["name", "Rate", "=N!$C$1*2"], ["rename-name", "Block", "Area"],
        ["calculate-range", "N!B2"], ["calculate"], ["insert-rows", "N", 2, 1], ["set", "N!A2", 100], ["calculate-range", "N!D1"],
        ["calculate"], ["delete-rows", "N", 4, 1], ["formula", "N!E2", "=D2+1"], ["calculate"], ["delete-name", "Twice"],
        ["set", "N!A3", 7], ["calculate-sheet", "N"], ["name", "Twice", "=LAMBDA(x,x*3)"], ["clear", "N!A1:A2"], ["calculate-full"],
        ["delete-cols", "N", 1, 1], ["calc-mode", "automatic"],
    ]
    case("manual-names", ["manual", "names", "structure"], "Names redefined, deleted, renamed and defined again, and rows and a column inserted and "
         "deleted through the cells formulas and names read, under manual calculation.", [{"name": "N", "cells": cells}], steps, names=names)


def manual_spills():
    cells = {"A1": 3, "B1": "=SEQUENCE(A1)", "C1": "=B1#*2", "D1": "=SUM(B1#)", "E1": "=COUNT(C1#)", "F1": "=INDEX(B1#,2)",
             "H1": "=SORT(J1:J4)", "J1": 4, "J2": 2, "J3": 3, "J4": 1, "K1": "=H1#+B1"}
    steps = [
        ["calc-mode", "manual"], ["set", "S!A1", 5], ["calculate-range", "S!B1"], ["calculate-range", "S!D1:E1"], ["calculate"],
        ["set", "S!B4", 99], ["calculate"], ["clear", "S!B4"], ["calculate"], ["formula", "S!C3", "=1+1"], ["calculate"],
        ["clear", "S!C3"], ["calculate-sheet", "S"], ["insert-rows", "S", 2, 1], ["calculate"], ["set", "S!A1", 2],
        ["formula", "S!G1", "=SEQUENCE(A1,2)"], ["calculate-range", "S!C1"], ["calculate"], ["set", "S!J2", 9], ["formula", "S!L1", "=H1#*2"],
        ["calculate-full"], ["delete-rows", "S", 2, 1], ["set", "S!A1", 4], ["calc-mode", "automatic"],
    ]
    case("manual-spills", ["manual", "spill"], "Spilled arrays under manual calculation: an input that resizes a spill, Range.Calculate of an anchor "
         "and of its readers, a spill blocked by a constant and by a formula, a row inserted through a spill, a spilling formula entered.",
         [{"name": "S", "cells": cells}], steps)


def manual_iteration():
    cells = {"A1": "=A1+1", "B1": 100, "B2": "=B1-B3", "B3": "=B2*0.3", "D1": "=B2+B3", "B5": "=B2+B3", "E1": 10, "E2": "=E1+E3/2", "E3": "=E2/2",
             "G1": "=A1*2"}
    steps = [
        ["calc-mode", "manual"], ["set", "I!B1", 200], ["calculate"], ["calculate"], ["calculate-sheet", "I"], ["calculate-range", "I!B2"],
        ["calculate-range", "I!A1"], ["set", "I!E1", 20], ["formula", "I!F1", "=F2+1"], ["formula", "I!F2", "=F1+1"], ["calculate"],
        ["max-iterations", 3], ["calculate"], ["set", "I!B1", 300], ["calculate-full"], ["iteration", False], ["calculate"],
        ["set", "I!B1", 400], ["calculate"], ["iteration", True], ["calculate"], ["calc-mode", "automatic"], ["set", "I!B1", 500],
    ]
    case("manual-iteration", ["manual", "circular", "iteration"], "Circular chains under iteration and manual calculation: an input edited, "
         "Calculate twice, sheet and Range.Calculate, a circular pair entered, the iteration limit changed, iteration switched off and on.",
         [{"name": "I", "cells": cells}], steps, iteration=[True, 10, 0.001])


def manual_range_ops():
    cells = {"A1": 1, "A2": 2, "A3": 3, "A4": 4, "A5": 5, "A6": 6, "B1": "=A1*2", "C1": "=B1+1", "D1": "=SUM(A1:A6)", "E1": "=A1&\"x\"",
             "G1": 30, "G2": 10, "G3": 20, "G4": 60, "G5": 50, "G6": 40, "I1": "=SUM(H1:H6)", "I2": "=H1", "I3": "=INDEX(H1:H6,2)"}
    fill = [["H1:H6", "=G1*10"]]
    steps = [
        ["calc-mode", "manual"], ["set", "R!A1", 10], ["fill-down", "R!B1:B6"], ["copy", "R!C1", "R!C2"], ["copy", "R!B1:C1", "R!K1"],
        ["fill-right", "R!D1:F1"], ["formula", "R!M1", "=B2+B3"], ["sort", "R!G1:H6", 1, "asc", False], ["set", "R!G1", 5],
        ["sort", "R!G1:H6", 1, "desc", False], ["name", "Twice", "=R!$A$1*2"], ["formula", "R!N1", "=Twice+1"],
        ["name", "Twice", "=R!$A$1*3"], ["formula", "R!N2", "=Twice+1"], ["insert-rows", "R", 1, 1], ["formula", "R!O2", "=B2+C2"],
        ["calculate"], ["delete-rows", "R", 1, 1], ["set", "R!A2", 7], ["clear", "R!B3:B4"], ["fill-down", "R!B2:B4"],
        ["calculate-range", "R!B2:B4"], ["copy", "R!A1:B6", "R!Q1"], ["calculate-sheet", "R"], ["set", "R!A3", 8],
        ["copy", "R!B3", "R!B5"], ["calc-mode", "automatic"],
    ]
    case("manual-range-ops", ["manual", "fill", "copy", "sort", "names"], "Fill, copy, sort, a name defined and redefined and a row inserted "
         "under manual calculation, with stale precedents: what Excel calculates as the formulas are placed and what stays as it was.",
         [{"name": "R", "cells": cells, "fill": fill}], steps)


def ref3d(name, description, steps, formula="=SUM(Bb:Dd!A1)"):
    sheets = [{"name": "Main", "cells": {"A1": formula, "A2": formula.replace("SUM", "COUNT"), "A3": "=SHEETS()"}}]
    for i, sheet in enumerate(["Aa", "Bb", "Cc", "Dd", "Ee"]):
        sheets.append({"name": sheet, "cells": {"A1": 10 ** i}})
    case(name, ["3d", "sheet"], description + " Aa to Ee hold 1, 10, 100, 1000, 10000, so the sum shows the sheets the reference covers.", sheets, steps)


def ref3d_cases():
    touch = ["set", "Ee!A1", 20000]
    ref3d("ref3d-span-moves", "A 3-D reference whose end points stay on their side while sheets move, come in, go out and are inserted.",
          [["move-sheet", "Dd", 6], touch, ["move-sheet", "Dd", 5], ["move-sheet", "Dd", 4], ["move-sheet", "Dd", 5], ["move-sheet", "Bb", 2],
           ["move-sheet", "Bb", 3], ["move-sheet", "Bb", 4], ["move-sheet", "Bb", 3], ["move-sheet", "Cc", 6], ["move-sheet", "Cc", 4],
           ["move-sheet", "Ee", 4], ["set", "Ee!A1", 30000], ["move-sheet", "Ee", 6], ["add-sheet", "New", 4], ["set", "New!A1", 5],
           ["add-sheet", "Edge", 7], ["set", "Edge!A1", 7], ["delete-sheet", "New"]])
    ref3d("ref3d-end-across", "The end sheet of a 3-D reference is moved before its start sheet: Excel rewrites the reference to end at the "
          "sheet that was before it.", [["move-sheet", "Dd", 3], touch, ["move-sheet", "Dd", 5], ["set", "Dd!A1", 2000]])
    ref3d("ref3d-start-across", "The start sheet of a 3-D reference is moved after its end sheet: Excel rewrites the reference to start at "
          "the sheet that was after it.", [["move-sheet", "Bb", 5], touch, ["move-sheet", "Bb", 3], ["set", "Bb!A1", 20]])
    ref3d("ref3d-two-sheets", "A 3-D reference over two sheets whose end sheet is moved before the start: Excel leaves a reference to one "
          "sheet.", [["move-sheet", "Cc", 3], touch, ["set", "Bb!A1", 20]], "=SUM(Bb:Cc!A1)")
    ref3d("ref3d-delete-ends", "The end sheets of a 3-D reference are deleted one by one, down to #REF!.",
          [["delete-sheet", "Dd"], touch, ["delete-sheet", "Bb"], ["set", "Cc!A1", 200], ["delete-sheet", "Cc"], touch])
    ref3d("ref3d-rename-ends", "The end sheets of a 3-D reference are renamed.",
          [["rename-sheet", "Dd", "Zz"], touch, ["rename-sheet", "Bb", "Yy"], ["set", "Yy!A1", 20], ["rename-sheet", "Zz", "Has Space"], ["set", "Cc!A1", 200]])


QUOTE_NAMES = ["A", "AB", "XFD", "XFE", "R", "C", "RC", "r", "c", "rc", "R1", "C1", "R1C1", "RC1", "R1C", "RR", "CC", "R2D2", "C3PO", "TRUE", "FALSE",
               "true", "A1", "a1", "Z99", "XFD1", "XFE1", "XFD1048576", "XFD1048577", "A0", "A01", "AAAA1", "_x", "x_y", "x.y", ".x", "1a", "12",
               "a-b", "a b", "été", "日本", "Sheet1", "Q4", "FY2024", "Mid", "Zz", "x!", "a,b", "a+b", "a&b", "a(b)", "a=b", "a<b",
               "#x", "$x", "x$1", "A1B", "A1.5", "E5", "1E5", "e", "pi", "SUM", "IF", "A_1", "x²", "T", "F", "N"]


def sheet_quotes():
    steps, last = [], "X"
    for name in QUOTE_NAMES:
        steps.append(["rename-sheet", last, name])
        last = name
    case("sheet-quotes", ["sheet", "formula-text"], "One sheet renamed through 70 names (column letters, cell addresses, R1C1 forms, TRUE, "
         "digits, punctuation, other scripts): the formula texts show which names Excel quotes, alone and in a 3-D span.",
         [{"name": "Main", "cells": {"A1": "=X!A1", "A2": "=SUM(X:Y!A1)"}}, {"name": "X", "cells": {"A1": 1}}, {"name": "Y", "cells": {"A1": 2}}], steps)


def iteration_reader():
    cells = {"E1": 100, "E2": "=E1-E3", "E3": "=E2*0.3", "H2": "=E2+E3", "D2": "=E2+E3", "E4": "=E2+E3", "B1": "=B2+1", "B2": "=B1+1", "A3": "=B1+B2", "C1": "=B1+B2"}
    steps = [["max-iterations", 1], ["set", "I!E1", 200], ["set", "I!E1", 300], ["calculate"], ["set", "I!E1", 400], ["max-iterations", 3],
             ["set", "I!E1", 500], ["calculate"], ["calculate-full"], ["set", "I!Z9", 1]]
    case("iteration-reader", ["circular", "iteration"], "A circular pair with formulas that read it from cells before, between and after "
         "the pair in cell order: under iteration each reader shows the pair as it was when the sweep passed the reader.",
         [{"name": "I", "cells": cells}], steps, iteration=[True, 10, 0.001])


def iteration_two_circles():
    """Two circles, one reading the other, with ordinary formulas around them in every order of cells."""
    a = "$A$1"
    def pair(first, second, source):
        return {first: f"={source}-{second}*0.5", second: f"={first}*0.25"}
    one, cells = {}, {"A1": 100}
    # The second circle reads an ordinary formula that reads the first: every order of the three that matters.
    one.update({**pair("B5", "B6", a), "B8": "=B5+B6", **pair("B10", "B11", "B8")})      # first, between, second
    one.update({**pair("C10", "C11", a), "C8": "=C10+C11", **pair("C5", "C6", "C8")})    # second, between, first
    one.update({**pair("D8", "D9", a), "D3": "=D8+D9", **pair("D11", "D12", "D3")})      # between, first, second
    one.update({**pair("E3", "E4", a), "E12": "=E3+E4", **pair("E6", "E7", "E12")})      # first, second, between
    one.update({**pair("F11", "F12", a), "F3": "=F11+F12", **pair("F6", "F7", "F3")})    # between, second, first
    one.update({**pair("G6", "G7", a), "G12": "=G6+G7", **pair("G3", "G4", "G12")})      # second, first, between
    # The second circle reads the first directly, after it, before it and laced with it.
    one.update({**pair("H3", "H4", a), **pair("H6", "H7", "H3+H4")})
    one.update({**pair("I6", "I7", a), **pair("I3", "I4", "I6+I7")})
    one.update({**pair("J3", "J6", a), **pair("J4", "J7", "J3+J6")})
    # Readers of readers, against the order of the cells.
    one.update({**pair("K6", "K7", a), "K4": "=K6+K7", "K3": "=K4*10", "K2": "=K3+1", "K10": "=K6+K7", "K9": "=K10*10", "K8": "=K9+1"})
    # Readers that also read an ordinary formula, before or after them.
    one.update({**pair("L6", "L7", a), "L2": f"={a}*2", "L12": f"={a}*3", "L3": "=L6+L2", "L4": "=L6+L12", "L9": "=L7+L2", "L10": "=L7+L12"})
    # Readers of two circles that do not read one another, before, between and after them; and of all by range.
    one.update({**pair("M5", "M6", a), **pair("M9", "M10", a), "M3": "=M5+M9", "M7": "=M6+M10", "M12": "=M5+M9", "M2": "=SUM(M5:M10)", "M13": "=SUM(M5:M10)"})
    # A circle that reads an ordinary formula after it.
    one.update({**pair("N5", "N6", "N12"), "N12": f"=N13*2", "N13": f"={a}+1", "N3": "=N12+1"})
    # A cell that refers only to itself, and its readers.
    one.update({"O6": f"=O6*0.5+{a}", "O4": "=O6+1", "O8": "=O6+1", "O3": "=O4*10", "O10": "=O9+1", "O9": "=O10*0.5+O8"})
    cells.update(one)
    edits = [["set", "T!A1", 200], ["set", "T!A1", 400], ["set", "T!A1", 1000], ["calculate"]]
    steps = edits + [["max-iterations", 2], ["set", "T!A1", 3000], ["set", "T!A1", 7000], ["max-iterations", 3], ["set", "T!A1", 100],
                     ["max-iterations", 100], ["max-change", 0.001], ["set", "T!A1", 500], ["calculate"], ["calculate-full"], ["set", "T!Z9", 1]]
    case("iteration-two-circles", ["circular", "iteration"], "Pairs of circles where one reads the other, directly or through an ordinary formula, in "
         "every order of the cells, and readers of readers: with one iteration each value shows what its formula read.",
         [{"name": "T", "cells": cells}], steps, iteration=[True, 1, 1e-9])


def iteration_two_circles_sheets():
    """The same across sheets, whose names, tab order and row order all differ."""
    sheets = [{"name": "beta", "cells": {"A1": 100, "C5": "=A1-C6*0.5", "C6": "=C5*0.25", "F1": "=Alpha!F2+1", "H3": "=Gamma!H1+1"}},
              {"name": "Gamma", "cells": {"C1": "=beta!C5+beta!C6", "F2": "=beta!A1-F3*0.5", "F3": "=F2*0.25", "H1": "=beta!A1-Alpha!H1*0.5"}},
              {"name": "Alpha", "cells": {"C2": "=Gamma!C1-C3*0.5", "C3": "=C2*0.25", "F2": "=Gamma!F2+Gamma!F3", "H1": "=Gamma!H1*0.25",
                                          "H5": "=H6*0.5+beta!H3", "H6": "=H5*0.25"}}]
    steps = [["set", "beta!A1", 200], ["set", "beta!A1", 400], ["set", "beta!A1", 1000], ["calculate"], ["max-iterations", 2], ["set", "beta!A1", 3000],
             ["max-iterations", 100], ["max-change", 0.001], ["set", "beta!A1", 500], ["calculate-full"]]
    case("iteration-two-circles-sheets", ["circular", "iteration", "cross-sheet"], "Two circles, one reading the other through an ordinary formula, on "
         "three sheets whose tab order is not the order of their names.", sheets, steps, iteration=[True, 1, 1e-9])


def iteration_accumulate():
    """Engine review G5 (dc-9a6gq): what a reader of an accumulating cell changes."""
    bare = {"A1": "=A1+C1", "C1": "=C1+1"}
    read = {"A1": "=A1+C1", "C1": "=C1+1", "B1": "=A1", "D1": "=A1+C1"}
    for name, cells, text in (("iteration-accumulate", bare, "alone"), ("iteration-accumulate-read", read, "with readers between and after")):
        steps = [["set", "S!Z9", 1], ["calculate"], ["max-iterations", 2], ["calculate"], ["formula", "S!A3", "=A3+C3"], ["formula", "S!C3", "=C3+1"],
                 ["formula", "S!B3", "=A3"], ["calculate"], ["max-iterations", 1], ["formula", "S!C5", "=C5+1"], ["formula", "S!A5", "=A5+C5"], ["calculate"], ["calculate-full"]]
        case(name, ["circular", "iteration"], f"A cell that adds a counting cell after it to itself, {text}.", [{"name": "S", "cells": dict(cells)}], steps,
             iteration=[True, 1, 0.001])


def iteration_generated():
    """A workbook of the engine's random ordering test that two linked circles kept from calculating (dc-h25d7.3)."""
    sheets = [
        {"name": "Zeta", "cells": {
            "B1": 2.0, "C1": "=B1+A1*0.5", "E1": "=B1+B1*0.5", "A2": "=SUM(A1:A1)+SUM(A1:A1)*0.5", "B2": 4.0, "C2": "=SUM(1:1)+SUM(A1:C1)*0.5",
            "D2": "=IF(B1>3,A1,2)+NoSuchFunction(A1)*0.5", "E2": "=SUM(B1:E1)+SUM(INDIRECT(\"B1:C1\"))*0.5", "B3": "=SEQUENCE(2,2)+SUM(B:E)",
            "C3": "=SEQUENCE(1,1)+A2", "D3": 4.0, "E3": "=SEQUENCE(2,1)+IF(E2>3,D2,2)", "A4": "=C3+SUM(2:3)*0.5", "B4": 0.0, "C4": 2.0,
            "D4": "=SUM(2:3)+SUM(D1:D2)*0.5", "E4": "=D1", "A5": "=NoSuchFunction(A4)+NoSuchFunction(D1)*0.5", "B5": "=C1+SUM(C1:E2)*0.5",
            "C5": "=NoSuchFunction(E1)+C3*0.5", "D5": "=SUM(C2:C2)", "E5": "=NoSuchFunction(C1)+D1*0.5", "A6": 6.0,
            "B6": "=NoSuchFunction(A1)+SUM(A4:C4)*0.5", "C6": 8.0, "D6": "=SUM(C3:D4)+E5*0.5", "E6": 8.0, "A7": 1.0, "B7": "=C4+E3*0.5", "C7": 1.0,
            "D7": "=SEQUENCE(2,1)+C5", "E7": "=SUM(alpha!D4:E5)+SUM(INDIRECT(\"B1:C2\"))*0.5", "A8": "=SUM(A1:B2)", "B8": "=B3",
            "C8": "=SUM(D5:E6)+SUM(A1:B5)*0.5", "D8": "=B6", "E8": "=SUM(INDIRECT(\"B6:C7\"))+SUM(Mid!D2:E6)*0.5", "A9": 1.0, "B9": "=SUM(A1:E4)",
            "C9": "=E3+SUM(3:5)*0.5", "D9": 5.0, "E9": 3.0, "A10": "=SUM(C2:D9)", "B10": 6.0, "C10": "=SUM(B5:E12)", "E10": "=A6",
            "A11": "=IF(B9>3,D5,2)+SUM(5:7)*0.5", "D11": "=B3", "A12": 3.0, "B12": "=SUM(INDIRECT(\"B8:C10\"))+NoSuchFunction(D5)*0.5", "C12": "=C3",
            "D12": "=IF(B3>3,B6,2)+SUM(B8:D9)*0.5",
        }},
        {"name": "alpha", "cells": {
            "A1": "=Zeta!D4+1*0.5", "B1": "=A1+NoSuchFunction(Zeta!C3)*0.5", "C1": "=A1", "D1": "=SUM(Zeta!B3:E6)+SUM(Zeta!E5:E9)*0.5",
            "E1": "=SUM(Zeta!C8:C11)", "A2": "=SUM(Zeta!D2:D4)+Zeta!A6*0.5", "B2": "=Zeta!D3", "C2": "=SEQUENCE(2,1)+SUM(Zeta!C1:E10)", "D2": 4.0,
            "E2": 8.0, "A3": 0.0, "B3": "=C2", "C3": 7.0, "D3": 7.0, "E3": "=SUM(1:2)", "A4": "=SUM(B:C)", "B4": "=SUM(A2:E3)+B2*0.5",
            "C4": "=Mid!C4+IF(D2>3,D1,2)*0.5", "D4": 7.0, "A5": "=Zeta!C6+NoSuchFunction(C3)*0.5", "B5": "=IF(Zeta!A2>3,Zeta!E9,2)+Zeta!E8*0.5",
            "D5": "=C1+NoSuchFunction(Zeta!A5)*0.5", "A6": 6.0, "B6": "=SUM(Zeta!A:D)+SUM(Mid!B2:D12)*0.5",
            "C6": "=SUM(INDIRECT(\"B2:C5\"))+SUM(B5:E5)*0.5", "D6": 3.0, "E6": "=SUM(A2:C4)", "A7": 4.0, "B7": 2.0,
            "C7": "=SUM(C3:D4)+SUM(A4:D4)*0.5", "D7": "=SUM(C4:D4)", "E7": "=Zeta!A4+A4*0.5", "A8": "=Zeta!A12", "B8": "=SUM(Zeta!C3:D6)",
            "C8": "=SUM(Zeta!C:D)", "D8": 6.0, "E8": "=SUM(B2:E3)", "A9": "=B4+SUM(Zeta!A:A)*0.5", "B9": "=Zeta!E4+C7*0.5", "D9": "=C5+SUM(1:6)*0.5",
            "A10": "=IF(Zeta!E4>3,Zeta!A3,2)", "B10": "=SUM(Zeta!C7:D10)+IF(Zeta!D6>3,Zeta!C10,2)*0.5",
            "C10": "=SUM(Zeta!B3:C9)+IF(Zeta!A4>3,Zeta!B6,2)*0.5", "D10": "=SUM(INDIRECT(\"B7:C8\"))",
            "E10": "=NoSuchFunction(Zeta!D2)+SUM(B3:E7)*0.5", "A11": "=Zeta!E4", "C11": "=Zeta!D12", "D11": 5.0, "E11": "=SUM(INDIRECT(\"B4:C8\"))",
            "A12": "=SUM(Zeta:Mid!A8:B12)", "B12": "=SUM(Zeta!C1:E3)+NoSuchFunction(Mid!E5)*0.5", "C12": 8.0, "D12": "=SUM(Zeta!D8:E10)", "E12": 7.0,
        }},
        {"name": "Mid", "cells": {
            "A1": "=alpha!A1+SUM(INDIRECT(\"alpha!B2:C6\"))*0.5", "B1": "=A1+A1*0.5", "C1": "=SEQUENCE(3,1)+alpha!D6", "D1": "=A1",
            "E1": "=D1+alpha!B2*0.5", "B2": "=NoSuchFunction(B1)+NoSuchFunction(alpha!C7)*0.5", "C2": "=Zeta!C7+D1*0.5", "D2": 0.0, "E2": "=A1",
            "A3": "=SUM(Zeta!A:B)", "B3": "=SUM(alpha!A1:C5)", "C3": 5.0, "D3": "=C1", "E3": 7.0, "A4": "=Zeta!D12", "B4": 2.0,
            "C4": "=SUM(INDIRECT(\"alpha!B7:C8\"))", "D4": 8.0, "E4": "=SUM(INDIRECT(\"Zeta!B1:C10\"))",
            "A5": "=SEQUENCE(1,1)+NoSuchFunction(Zeta!C2)", "B5": "=SUM(Zeta:Mid!A1:B3)", "C5": "=Zeta!D12", "D5": "=SEQUENCE(2,1)+D2", "A6": 5.0,
            "B6": "=E5", "D6": "=Zeta!A11", "E6": "=A3", "A7": 5.0, "B7": "=NoSuchFunction(Zeta!C12)+SUM(Zeta:Mid!A3:B5)*0.5", "C7": 7.0,
            "D7": "=Zeta!E8+SUM(alpha!B4:E6)*0.5", "E7": "=Zeta!C4+SUM(Zeta!D:E)*0.5", "A8": "=Zeta!B3",
            "B8": "=SUM(INDIRECT(\"alpha!B10:C11\"))+SUM(Zeta:Mid!A3:B4)*0.5", "C8": "=SUM(alpha!A3:D10)+SUM(Zeta:Mid!A1:B3)*0.5",
            "D8": "=SUM(alpha!B1:E7)+SUM(alpha!E:E)*0.5", "E8": "=SUM(B4:B7)+alpha!C12*0.5", "A9": "=SUM(alpha!E11:E12)+SUM(Zeta!D7:D12)*0.5",
            "B9": "=SUM(Zeta!C:E)+Zeta!B11*0.5", "C9": "=SUM(C1:D2)", "D9": "=B2", "E9": "=E1", "A10": "=SUM(INDIRECT(\"Zeta!B1:C3\"))", "B10": 4.0,
            "C10": "=alpha!C9", "D10": "=SUM(3:9)+NoSuchFunction(C5)*0.5", "E10": "=SUM(Zeta:Mid!A3:B5)+NoSuchFunction(alpha!B2)*0.5",
            "A11": "=Zeta!A9+SUM(Zeta!A2:C8)*0.5", "B11": 7.0, "C11": 0.0, "D11": "=SUM(alpha!A5:E10)", "E11": "=SUM(Zeta!A:B)", "A12": "=alpha!B2",
            "B12": 6.0, "C12": 5.0, "D12": "=SUM(C4:E4)+SUM(alpha!B:C)*0.5", "E12": "=A10",
        }},
    ]
    case("iteration-generated", ["circular", "iteration"], "A generated workbook in which two circles read one another with ordinary formulas between them (dc-h25d7.3).",
         sheets, [["calculate-full"], ["set", "Zeta!B1", 5], ["calculate"]], iteration=[True, 4, 0.001])


def iteration_dynamic_readers():
    """Readers that find a circle only when they are evaluated, and readers that may take a way around it."""
    def pair(first, second, source="$A$1"):
        return {first: f"={source}-{second}*0.5", second: f"={first}*0.25"}
    cells = {"A1": 100, "A2": 1}
    cells.update({**pair("B5", "B6"), "B3": '=INDIRECT("B5")+1', "B2": "=B3*10", "B4": "=B8*2", "B8": '=INDIRECT("B5")+1', "B9": "=B8*10", "B7": "=B9+1"})
    cells.update({**pair("C5", "C6"), "C3": '=INDIRECT(IF($A$2=1,"C5","A1"))', "C2": "=C3+1", "C8": '=INDIRECT(IF($A$2=1,"C5","A1"))', "C7": "=C8+1"})
    cells.update({**pair("D5", "D6"), "D3": "=OFFSET($A$1,4,3)", "D2": "=D3+1", "D8": "=OFFSET($A$1,4,3)", "D7": "=D8+1"})
    cells.update({**pair("F5", "F6"), "F3": "=IF($A$2=1,F5,$A$1)", "F2": "=F3+1", "F8": "=IF($A$2=1,F5,$A$1)", "F7": "=F8+1"})
    cells.update({**pair("G8", "G9"), **pair("G5", "G6", 'INDIRECT("G8")'), "G3": "=G5+1", "G11": '=INDIRECT("G12")', "G12": '=INDIRECT("G5")', "G10": "=G11+1"})
    steps = [["set", "D!A1", 200], ["set", "D!A1", 400], ["set", "D!A2", 2], ["set", "D!A1", 1000], ["set", "D!A2", 1], ["set", "D!A1", 2000],
             ["formula", "D!H3", '=INDIRECT("C5")'], ["formula", "D!H2", "=H3+1"], ["formula", "D!H8", '=INDIRECT("C6")'], ["formula", "D!H7", "=H8+1"],
             ["set", "D!A1", 3000], ["calculate"], ["calculate-full"], ["calculate-rebuild"], ["max-iterations", 3], ["set", "D!A1", 100], ["set", "D!A2", 2], ["set", "D!A2", 1]]
    case("iteration-dynamic-readers", ["circular", "iteration", "dynamic"], "Formulas that read a circle through INDIRECT or OFFSET, or only in one "
         "branch of an IF, before and after it, with their own readers.", [{"name": "D", "cells": cells}], steps, iteration=[True, 1, 1e-9])


def iteration_state_text():
    """A cell that keeps a tick and a balance in one text, with its readers above it and below it (the StockTicked sample)."""
    def balance(state, tick):
        first = f'FIND("|",{state})'; second = f'FIND("|",{state},{first}+1)'
        stamp = f'IFERROR(LEFT({state},{first}-1),"")'
        current = f'--MID({state},{first}+1,{second}-{first}-1)'; previous = f'--MID({state},{second}+1,32767)'
        return [f'=IF({stamp}=B7&":"&{tick},{state},IF({tick}=0,B7&":0|"&B2&"|"&B2,IF({stamp}=B7&":"&({tick}-1),'
                f'B7&":"&{tick}&"|"&MAX(0,{current}-B3)&"|"&{current},{state})))', "=" + current, "=" + previous]
    above, below = balance("B11", "B8"), balance("D9", "D8")
    cells = {"B2": 400, "B3": 100, "B6": 0, "B7": 0, "B8": "=B6", "D8": "=B6",
             "B9": above[1], "B10": above[2], "B11": above[0], "D9": below[0], "D10": below[1], "D11": below[2]}
    steps = [["set", "S!Z9", 1], ["calculate"], ["calculate-full"], ["calculate-rebuild"], ["set", "S!B6", 1], ["calculate"], ["set", "S!B3", 40],
             ["calculate-full"], ["set", "S!B6", 2], ["calculate-rebuild"], ["set", "S!B7", 1], ["set", "S!B6", 0], ["calculate"],
             ["formula", "S!B11", above[0]], ["calculate-full"], ["formula", "S!D9", below[0]], ["calculate-full"]]
    case("iteration-state-text", ["circular", "iteration"], "A cell that keeps a tick and a balance in one text, with its readers above it "
         "and below it.", [{"name": "S", "cells": cells}], steps, iteration=[True, 1, 0.001])


def async_xll():
    cells = {"A1": 3, "A2": 7, "B1": "=AsyncUI(A1,300)", "C1": "=B1*2", "D1": "=XBefore(A1)+AsyncUI(A1+1,300)", "E1": "=XAfter(D1+1)", "F1": "=A1*10",
             "B2": "=AsyncUI(A2,300)+B1", "C2": "=SUM(B1:B2)", "A4": "=AsyncUI(AsyncUI(A1,200)+1,200)", "B4": "=IF(A1>4,AsyncUI(A2,300),-1)"}
    steps = [["set", "A!A1", 5], ["wait-async"], ["formula", "A!G1", "=AsyncUI(A1*2,300)"], ["wait-async"], ["calc-mode", "manual"], ["set", "A!A1", 8],
             ["calculate"], ["wait-async"], ["calculate"], ["set", "A!A2", 1], ["calculate-sheet", "A"], ["wait-async"], ["calc-mode", "automatic"],
             ["wait-async"], ["calculate-full"], ["wait-async"], ["set", "A!A2", 9], ["wait-async"], ["set", "A!A1", 2], ["wait-async"],
             ["set", "A!A1", {"e": "#N/A"}], ["wait-async"], ["set", "A!A1", 6], ["wait-async"]]
    case("async-xll", ["async", "chain"], "Asynchronous XLL calls (the P07 probe add-in: AsyncUI(value, ms) answers its value after the "
         "delay; XBefore and XAfter answer their argument) alone, chained, nested and under a condition; inputs edited under automatic "
         "and manual calculation. Read through COM, Excel shows each step with the calls returned.", [{"name": "A", "cells": cells}], steps,
         xll=["ww8-async"])


def rtd():
    cells = {"C1": 5, "A1": "=X5.RtdValue()", "B1": "=A1*2", "D1": "=C1+A1", "A2": "=X5.RtdValue()", "E1": "=SUM(A1:A2)", "F1": "=IF(A1>10,C1,-C1)"}
    steps = [["wait", 3000], ["set", "R!C1", 6], ["wait", 2500], ["formula", "R!A3", "=X5.RtdValue()+1"], ["wait", 2500], ["calc-mode", "manual"],
             ["set", "R!C1", 7], ["wait", 2500], ["calculate"], ["calc-mode", "automatic"], ["clear", "R!A2"], ["wait", 2500], ["calculate-full"],
             ["wait", 2500], ["clear", "R!A1"], ["clear", "R!A3"], ["wait", 2500], ["formula", "R!A1", "=X5.RtdValue()"], ["wait", 3000]]
    case("rtd", ["async", "rtd"], "RTD through the X5 reference server (X5.RtdValue(): the topic starts at 1 and the server sends 42 a "
         "quarter of a second later; Excel takes updates at its throttle interval): the first reading, the update, dependents, manual "
         "calculation, the last subscriber cleared and a new one.", [{"name": "R", "cells": cells}], steps, xll=["x5"])


# --- functions over changing inputs -------------------------------------------------------------------

def functions_case(name, family, description, inputs, items, domains, rounds, extra_cells=None, sheet="F"):
    rng = random.Random(name)
    cells = dict(inputs)
    if extra_cells:
        cells.update(extra_cells)
    cells.update(formulas("H", 1, items))
    steps = vary(rng, sheet, domains, rounds)
    case(name, ["functions", family], description, [{"name": sheet, "cells": cells}], steps)


def functions_financial():
    inputs = {"A1": 0.05, "A2": 10, "A3": -100, "A4": 1000, "A5": 0, "A6": 0, "A7": 45000, "A8": 47000, "A9": 0.04, "A10": 0.05,
              "A11": 100, "A12": 2, "A13": 0, "A14": 10000, "A15": 1000, "A16": 5, "A17": 2}
    extra = {"B1": -1000, "B2": 200, "B3": 300, "B4": 400, "B5": 500, "B6": 100, "B8": 0.03, "B9": 0.04, "B10": 0.05,
             "C1": 45000, "C2": 45100, "C3": 45250, "C4": 45400, "C5": 45700, "C6": 46000}
    items = [
        "=PMT(A1/12,A2*12,A4,A5,A6)", "=PV(A1,A2,A3,A5,A6)", "=FV(A1,A2,A3,A4,A6)", "=NPER(A1,A3,A4,A5,A6)", "=RATE(A2,A3,A4,A5,A6)",
        "=IPMT(A1,A17,A2,A4)", "=PPMT(A1,A17,A2,A4)", "=CUMIPMT(A1,A2,A4,1,A17,0)", "=CUMPRINC(A1,A2,A4,1,A17,0)", "=NPV(A1,B1:B6)",
        "=IRR(B1:B6)", "=MIRR(B1:B6,A1,A10)", "=XNPV(A1,B1:B6,C1:C6)", "=XIRR(B1:B6,C1:C6)", "=EFFECT(A1,A12)", "=NOMINAL(A1,A12)",
        "=SLN(A14,A15,A16)", "=SYD(A14,A15,A16,A17)", "=DB(A14,A15,A16,A17)", "=DDB(A14,A15,A16,A17)", "=VDB(A14,A15,A16,0,A17)",
        "=PRICE(A7,A8,A9,A10,A11,A12,A13)", "=YIELD(A7,A8,A9,95,A11,A12,A13)", "=DURATION(A7,A8,A9,A10,A12,A13)",
        "=MDURATION(A7,A8,A9,A10,A12,A13)", "=ACCRINT(A7-200,A7-20,A7,A9,1000,A12,A13)", "=ACCRINTM(A7,A8,A9,1000,A13)",
        "=DISC(A7,A8,95,A11,A13)", "=INTRATE(A7,A8,1000,1100,A13)", "=RECEIVED(A7,A8,1000,A1,A13)", "=PRICEDISC(A7,A8,A1,A11,A13)",
        "=PRICEMAT(A7,A8,A7-100,A9,A10,A13)", "=YIELDDISC(A7,A8,95,A11,A13)", "=YIELDMAT(A7,A8,A7-100,A9,95,A13)",
        "=TBILLEQ(A7,A7+180,A1)", "=TBILLPRICE(A7,A7+180,A1)", "=TBILLYIELD(A7,A7+180,95)", "=COUPDAYBS(A7,A8,A12,A13)",
        "=COUPDAYS(A7,A8,A12,A13)", "=COUPDAYSNC(A7,A8,A12,A13)", "=COUPNCD(A7,A8,A12,A13)", "=COUPNUM(A7,A8,A12,A13)",
        "=COUPPCD(A7,A8,A12,A13)", "=DOLLARDE(1.02+A1,16)", "=DOLLARFR(1.125+A1,16)", "=FVSCHEDULE(A4,B8:B10)", "=ISPMT(A1,A17,A2,A4)",
        "=PDURATION(A1,A4,A4*2)", "=RRI(A2,A4,A4*2)", "=AMORLINC(A14,A7,A7+100,A15,1,0.15,A13)", "=AMORDEGRC(A14,A7,A7+100,A15,1,0.15,1)",
        "=ODDFPRICE(A7,A8,A7-100,A7+80,A9,A10,A11,A12,A13)", "=ODDFYIELD(A7,A8,A7-100,A7+80,A9,98,A11,A12,A13)",
        "=ODDLPRICE(A7,A8,A7-100,A9,A10,A11,A12,A13)", "=ODDLYIELD(A7,A8,A7-100,A9,98,A11,A12,A13)",
        "=PMT(A1,A2,A4)", "=FV(A1/12,A2*12,A3)", "=PV(A1/4,A2*4,A3,A4)", "=NPER(A1/12,A3,A4)", "=RATE(A2*12,A3,A4)*12",
        "=IPMT(A1/12,A17,A2*12,A4,A5,1)", "=PPMT(A1/12,A17,A2*12,A4,A5,1)", "=NPV(A10,B2:B6)+B1", "=XNPV(A10,B1:B6,C1:C6)",
    ]
    domains = {"A1": uni(0.001, 0.25), "A2": integer(1, 40), "A3": uni(-500, -10, 2), "A4": uni(100, 100000, 2), "A7": integer(40000, 46000),
               "A8": integer(46500, 52000), "A9": uni(0.005, 0.12, 4), "A10": uni(0.005, 0.15), "A12": pick(1, 2, 4), "A13": pick(0, 1, 2, 3, 4),
               "A14": uni(1000, 50000, 2), "A16": integer(3, 15), "A17": integer(1, 3), "B1": uni(-5000, -500, 2), "B3": uni(50, 900, 2),
               "A6": pick(0, 1)}
    functions_case("functions-financial", "financial", "Financial functions over inputs that change one at a time.", inputs, items, domains, 3, extra)


def functions_statistical():
    rng = random.Random("functions-statistical-data")
    inputs = {"A1": 1.5, "A2": 1, "A3": 2, "A4": 0.3, "A5": 20, "A6": 7, "A7": 2.5, "A8": 1.5, "A9": 5, "A10": 12, "A11": 3.2}
    extra = {}
    for i in range(1, 13):
        extra[f"D{i}"] = round(rng.uniform(0.5, 9.5), 3)
        extra[f"E{i}"] = round(rng.uniform(1, 20), 3)
    items = [
        "=NORM.DIST(A1,A2,A3,TRUE)", "=NORM.DIST(A1,A2,A3,FALSE)", "=NORM.INV(A4,A2,A3)", "=NORM.S.DIST(A1,TRUE)", "=NORM.S.DIST(A1,FALSE)",
        "=NORM.S.INV(A4)", "=T.DIST(A1,A9,TRUE)", "=T.DIST(A1,A9,FALSE)", "=T.DIST.2T(ABS(A1),A9)", "=T.DIST.RT(A1,A9)", "=T.INV(A4,A9)",
        "=T.INV.2T(A4,A9)", "=CHISQ.DIST(A1,A9,TRUE)", "=CHISQ.DIST(A1,A9,FALSE)", "=CHISQ.DIST.RT(A1,A9)", "=CHISQ.INV(A4,A9)",
        "=CHISQ.INV.RT(A4,A9)", "=F.DIST(A1,A9,A10,TRUE)", "=F.DIST(A1,A9,A10,FALSE)", "=F.DIST.RT(A1,A9,A10)", "=F.INV(A4,A9,A10)",
        "=F.INV.RT(A4,A9,A10)", "=BETA.DIST(A4,A7,A8,TRUE)", "=BETA.DIST(A4,A7,A8,FALSE)", "=BETA.INV(A4,A7,A8)",
        "=GAMMA.DIST(A1,A7,A8,TRUE)", "=GAMMA.DIST(A1,A7,A8,FALSE)", "=GAMMA.INV(A4,A7,A8)", "=GAMMA(A7)", "=GAMMALN(A7)",
        "=GAMMALN.PRECISE(A7)", "=BINOM.DIST(A6,A5,A4,TRUE)", "=BINOM.DIST(A6,A5,A4,FALSE)", "=BINOM.INV(A5,A4,0.5)",
        "=BINOM.DIST.RANGE(A5,A4,2,A6)", "=NEGBINOM.DIST(A6,A5,A4,TRUE)", "=NEGBINOM.DIST(A6,A5,A4,FALSE)", "=POISSON.DIST(A6,A11,TRUE)",
        "=POISSON.DIST(A6,A11,FALSE)", "=EXPON.DIST(A1,A11,TRUE)", "=EXPON.DIST(A1,A11,FALSE)", "=WEIBULL.DIST(A1,A7,A8,TRUE)",
        "=WEIBULL.DIST(A1,A7,A8,FALSE)", "=LOGNORM.DIST(A1,A2,A3,TRUE)", "=LOGNORM.DIST(A1,A2,A3,FALSE)", "=LOGNORM.INV(A4,A2,A3)",
        "=HYPGEOM.DIST(3,A6,A5,50,TRUE)", "=HYPGEOM.DIST(3,A6,A5,50,FALSE)", "=CONFIDENCE.NORM(0.05,A3,A5)", "=CONFIDENCE.T(0.05,A3,A5)",
        "=PHI(A1)", "=GAUSS(A1)", "=STANDARDIZE(A1,A2,A3)", "=FISHER(A4)", "=FISHERINV(A1)", "=ERF(A1)", "=ERFC(A1)", "=ERF.PRECISE(A1)",
        "=ERFC.PRECISE(A1)", "=AVERAGE(D1:D12)", "=MEDIAN(D1:D12)", "=STDEV.S(D1:D12)", "=STDEV.P(D1:D12)", "=VAR.S(D1:D12)",
        "=VAR.P(D1:D12)", "=SKEW(D1:D12)", "=SKEW.P(D1:D12)", "=KURT(D1:D12)", "=DEVSQ(D1:D12)", "=AVEDEV(D1:D12)", "=GEOMEAN(D1:D12)",
        "=HARMEAN(D1:D12)", "=TRIMMEAN(D1:D12,0.2)", "=PERCENTILE.INC(D1:D12,A4)", "=PERCENTILE.EXC(D1:D12,A4)", "=QUARTILE.INC(D1:D12,1)",
        "=QUARTILE.EXC(D1:D12,3)", "=PERCENTRANK.INC(D1:D12,A1+2)", "=PERCENTRANK.EXC(D1:D12,A1+2)", "=RANK.AVG(D3,D1:D12)",
        "=RANK.EQ(D3,D1:D12,1)", "=LARGE(D1:D12,3)", "=SMALL(D1:D12,3)", "=CORREL(D1:D12,E1:E12)", "=PEARSON(D1:D12,E1:E12)",
        "=RSQ(D1:D12,E1:E12)", "=COVARIANCE.P(D1:D12,E1:E12)", "=COVARIANCE.S(D1:D12,E1:E12)", "=SLOPE(E1:E12,D1:D12)",
        "=INTERCEPT(E1:E12,D1:D12)", "=STEYX(E1:E12,D1:D12)", "=FORECAST.LINEAR(A1,E1:E12,D1:D12)", "=T.TEST(D1:D12,E1:E12,2,2)",
        "=T.TEST(D1:D12,E1:E12,1,1)", "=T.TEST(D1:D12,E1:E12,2,3)", "=F.TEST(D1:D12,E1:E12)", "=CHISQ.TEST(D1:D6,E1:E6)",
        "=Z.TEST(D1:D12,A2,A3)", "=SUMSQ(D1:D12)", "=SUMX2MY2(D1:D12,E1:E12)", "=SUMX2PY2(D1:D12,E1:E12)", "=SUMXMY2(D1:D12,E1:E12)",
        "=SUM(LINEST(E1:E12,D1:D12,TRUE,TRUE))", "=INDEX(LINEST(E1:E12,D1:D12,TRUE,TRUE),3,1)", "=INDEX(LOGEST(E1:E12,D1:D12),1,1)",
        "=TREND(E1:E12,D1:D12,A1)", "=GROWTH(E1:E12,D1:D12,A1)", "=SUM(FREQUENCY(D1:D12,{2,4,6,8}))", "=PROB(D1:D4,{0.1,0.2,0.3,0.4},1,9)",
        "=MODE.SNGL(ROUND(D1:D12,0))", "=STDEVA(D1:D12)", "=VARA(D1:D12)", "=PERMUT(A5,A6)", "=NORM.INV(A4,0,1)-NORM.S.INV(A4)",
    ]
    domains = {"A1": uni(0.05, 6), "A2": uni(-2, 2), "A3": uni(0.2, 5), "A4": uni(0.001, 0.999), "A5": integer(8, 60), "A6": integer(0, 8),
               "A7": uni(0.3, 9), "A8": uni(0.3, 6), "A9": integer(1, 40), "A10": integer(1, 60), "A11": uni(0.1, 12), "D3": uni(0.5, 9.5, 3),
               "E7": uni(1, 20, 3), "D11": uni(0.5, 9.5, 3)}
    functions_case("functions-statistical", "statistical", "Distributions and descriptive statistics over inputs that change one at a time.",
                   inputs, items, domains, 3, extra)


def functions_engineering():
    inputs = {"A1": 2.5, "A2": 2, "A3": "3+4i", "A4": "1-2i", "A5": 255, "A6": 12}
    items = [
        "=BESSELJ(A1,A2)", "=BESSELY(A1,A2)", "=BESSELI(A1,A2)", "=BESSELK(A1,A2)", "=ERF(A1)", "=ERF(0.1,A1)", "=ERFC(A1)",
        "=IMABS(A3)", "=IMARGUMENT(A3)", "=IMREAL(A3)", "=IMAGINARY(A3)", "=IMCONJUGATE(A3)", "=IMSUM(A3,A4)", "=IMSUB(A3,A4)",
        "=IMPRODUCT(A3,A4)", "=IMDIV(A3,A4)", "=IMPOWER(A3,A2)", "=IMSQRT(A3)", "=IMEXP(A4)", "=IMLN(A3)", "=IMLOG10(A3)", "=IMLOG2(A3)",
        "=IMSIN(A4)", "=IMCOS(A4)", "=IMTAN(A4)", "=IMSINH(A4)", "=IMCOSH(A4)", "=IMSEC(A4)", "=IMCSC(A4)", "=IMCOT(A4)", "=IMSECH(A4)",
        "=IMCSCH(A4)", "=COMPLEX(A1,A2)", "=COMPLEX(A1,-A2,\"j\")", "=DEC2BIN(A6)", "=DEC2HEX(A5)", "=DEC2OCT(A5)", "=BIN2DEC(DEC2BIN(A6))",
        "=HEX2DEC(DEC2HEX(A5))", "=OCT2DEC(DEC2OCT(A5))", "=HEX2BIN(DEC2HEX(A6))", "=BIN2HEX(DEC2BIN(A6),4)", "=OCT2BIN(DEC2OCT(A6))",
        "=BIN2OCT(DEC2BIN(A6))", "=HEX2OCT(DEC2HEX(A5))", "=OCT2HEX(DEC2OCT(A5))", "=BITAND(A5,A6)", "=BITOR(A5,A6)", "=BITXOR(A5,A6)",
        "=BITLSHIFT(A5,2)", "=BITRSHIFT(A5,2)", "=DELTA(A5,A6)", "=GESTEP(A1,A2)", "=CONVERT(A1,\"m\",\"ft\")", "=CONVERT(A1,\"C\",\"F\")",
        "=CONVERT(A1,\"kg\",\"lbm\")", "=CONVERT(A1,\"day\",\"sec\")", "=CONVERT(A1,\"J\",\"cal\")", "=CONVERT(A1,\"mi\",\"km\")",
        "=CONVERT(A1,\"gal\",\"l\")", "=CONVERT(A1,\"atm\",\"Pa\")", "=CONVERT(A1,\"HP\",\"W\")", "=CONVERT(A1,\"K\",\"Rank\")",
        "=CONVERT(A1,\"in\",\"mm\")", "=CONVERT(A1,\"yr\",\"hr\")", "=CONVERT(A1,\"T\",\"ga\")", "=CONVERT(A1,\"tsp\",\"ml\")",
        "=IMABS(IMPOWER(A3,A1))", "=IMREAL(IMEXP(A3))", "=IMAGINARY(IMLN(A4))", "=IMABS(IMSQRT(A4))", "=IMARGUMENT(IMPRODUCT(A3,A4))",
        "=BESSELJ(A1*3,0)", "=BESSELY(A1/3,1)", "=BESSELI(A1/2,3)", "=BESSELK(A1*2,0)",
    ]
    domains = {"A1": uni(0.05, 30), "A2": integer(0, 6), "A3": pick("3+4i", "-1.5+2.25i", "0.001-7i", "12", "5i", "-2-2i", "1e3+1e-3i"),
               "A4": pick("1-2i", "0.5+0.5i", "-3+0.25i", "2", "-i", "1.25-0.75i"), "A5": integer(0, 100000), "A6": integer(0, 511)}
    functions_case("functions-engineering", "engineering", "Bessel, error, complex, base and unit functions over inputs that change one at a time.",
                   inputs, items, domains, 6)


def functions_math():
    inputs = {"A1": 0.7, "A2": 3.3, "A3": 7, "A4": 3, "A5": 10000000000}
    extra = {"B1": 2, "C1": 1, "D1": 0.5, "B2": -1, "C2": 3, "D2": 2, "B3": 0.25, "C3": 4, "D3": -2}
    items = [
        "=SIN(A1)", "=COS(A1)", "=TAN(A1)", "=ASIN(A1)", "=ACOS(A1)", "=ATAN(A1)", "=ATAN2(A1,A2)", "=SINH(A1)", "=COSH(A1)", "=TANH(A1)",
        "=ASINH(A1)", "=ACOSH(A2)", "=ATANH(A1)", "=SEC(A1)", "=CSC(A1)", "=COT(A1)", "=SECH(A1)", "=CSCH(A1)", "=COTH(A1)", "=ACOT(A1)",
        "=ACOTH(A2)", "=EXP(A1)", "=LN(A2)", "=LOG10(A2)", "=LOG(A2,A1+1)", "=POWER(A2,A1)", "=SQRT(A2)", "=SQRTPI(A2)", "=PI()*A1",
        "=DEGREES(A1)", "=RADIANS(A2)", "=FACT(A3)", "=FACTDOUBLE(A3)", "=COMBIN(A3+A4,A4)", "=COMBINA(A3,A4)", "=PERMUT(A3+A4,A4)",
        "=PERMUTATIONA(A3,A4)", "=MULTINOMIAL(A3,A4,2)", "=GCD(A3*6,A4*4)", "=LCM(A3,A4)", "=MOD(A5,A3)", "=QUOTIENT(A5,A3)",
        "=ROUND(A2*A1,2)", "=ROUNDUP(A2*A1,1)", "=ROUNDDOWN(A2*A1,1)", "=MROUND(A2,0.25)", "=CEILING.MATH(A2,0.5)", "=FLOOR.MATH(-A2,0.5)",
        "=CEILING.PRECISE(A2,0.3)", "=FLOOR.PRECISE(A2,0.3)", "=ISO.CEILING(A2,0.7)", "=INT(-A2)", "=TRUNC(A2*A1,3)", "=EVEN(A2)", "=ODD(A2)",
        "=SIGN(A1-0.5)", "=ABS(A1-A2)", "=SERIESSUM(A1,0,1,{1,2,3,4})", "=MDETERM(B1:D3)", "=SUM(MINVERSE(B1:D3))", "=SUM(MMULT(B1:D3,B1:D3))",
        "=SUMPRODUCT(B1:D1,B2:D2)*A1", "=BASE(A3*37,2)", "=DECIMAL(\"FF\",16)+A3", "=ROMAN(A3*100)", "=ARABIC(ROMAN(A3*11))",
        "=A1^A2", "=A2^A1", "=A1*A2-A2/A1", "=EXP(LN(A2)*A1)", "=10^A1", "=2^(A3/4)", "=(1+A1/A5)^A5", "=SQRT(A1^2+A2^2)",
        "=SUM(A1:A4)/A5", "=A1&\"\"", "=A2/3&\"\"", "=A5*A1&\"\"", "=1/A3", "=A1-A2+A2-A1", "=ROUND(A1*A5,-3)", "=MOD(-A2,A1)",
        "=SUMSQ(A1:A4)", "=PRODUCT(A1:A4)", "=AGGREGATE(9,0,A1:A4)", "=SUBTOTAL(1,A1:A4)", "=LOG(A5,A3)", "=EXP(-A2*A2)", "=LN(1+A1/A5)",
        "=COS(A5)", "=SIN(A5*A1)", "=TAN(A2*100)", "=ATAN2(-A1,-A2)", "=CEILING(A2,0.1)", "=FLOOR(A2,0.1)", "=ROUND(A1,15)",
    ]
    domains = {"A1": uni(0.001, 0.999), "A2": uni(1.001, 50), "A3": integer(1, 20), "A4": integer(1, 8), "A5": pick(10000000000, 123456789.125, 1e15, 3e7, 99999.5),
               "B1": uni(-5, 5, 3), "D3": uni(-5, 5, 3)}
    functions_case("functions-math", "math", "Trigonometric, exponential, rounding, combinatorial and matrix functions and operators "
                   "over inputs that change one at a time.", inputs, items, domains, 6, extra)


def functions_text():
    inputs = {"A1": "Hello, World", "A2": "o", "A3": 3, "A4": 1234.5678, "A5": " padded  text ", "A6": "a,b;c,d"}
    items = [
        "=LEN(A1)", "=LEFT(A1,A3)", "=RIGHT(A1,A3)", "=MID(A1,A3,4)", "=IFERROR(FIND(A2,A1),-1)", "=IFERROR(SEARCH(A2,A1),-1)",
        "=SUBSTITUTE(A1,A2,\"0\")", "=SUBSTITUTE(A1,A2,\"0\",2)", "=REPLACE(A1,2,A3,\"xy\")", "=REPT(A2,A3)", "=UPPER(A1)", "=LOWER(A1)",
        "=PROPER(A1)", "=TRIM(A5)", "=CLEAN(A5)", "=CONCAT(A1,A2,A3)", "=TEXTJOIN(\"-\",TRUE,A1:A4)", "=TEXT(A4,\"0.00\")",
        "=TEXT(A4,\"#,##0.0\")", "=TEXT(A4,\"0.00E+00\")", "=TEXT(A4,\"0%\")", "=TEXT(A4,\"yyyy-mm-dd\")", "=TEXT(A4,\"hh:mm:ss\")",
        "=TEXT(A4,\"[h]:mm\")", "=TEXT(A4,\"dddd, mmmm d\")", "=FIXED(A4,2)", "=FIXED(A4,-1,TRUE)", "=DOLLAR(A4,1)", "=VALUE(\"12.5\")+A3",
        "=NUMBERVALUE(\"1.234,5\",\",\",\".\")+A3", "=CODE(A1)", "=CHAR(65+A3)", "=UNICODE(A1)", "=UNICHAR(960+A3)", "=EXACT(A1,PROPER(A1))",
        "=T(A1)&T(A4)", "=N(A4)+N(A1)", "=IFERROR(TEXTBEFORE(A1,A2),\"none\")", "=IFERROR(TEXTAFTER(A1,A2),\"none\")",
        "=TEXTJOIN(\"|\",FALSE,TEXTSPLIT(A6,\",\",\";\",,,\"?\"))", "=VALUETOTEXT(A4)", "=VALUETOTEXT(A1,1)", "=ARRAYTOTEXT(A1:A4,1)",
        "=LEN(TRIM(A5))", "=TEXT(A4,\"0.000000000000000\")", "=TEXT(A4/3,\"0.00000000000000000\")", "=A4&\"\"", "=A4/7&\"\"", "=A4*1E+20&\"\"",
        "=A4/1E+20&\"\"", "=TEXT(A4,\"General\")", "=TEXT(A4,\"# ?/?\")", "=TEXT(A4,\"000000.000\")", "=TEXT(-A4,\"0.0;(0.0)\")",
        "=TEXT(A4,\"$#,##0.00\")", "=TEXT(A4,\"0.0,\")", "=TEXT(A4,\"@\")", "=TEXT(A1,\"0.00\")", "=VALUE(TEXT(A4,\"0.0000\"))",
        "=LEN(A4&\"\")", "=LEFT(A4,4)", "=A1=A5", "=A1<A5", "=A1&A2>A5", "=LENB(A1)", "=ASC(A1)", "=DBCS(A2)", "=NUMBERVALUE(A3&\"%\")",
        "=TEXT(A3,\"00\")&TEXT(A4,\"0\")", "=CONCATENATE(A1,\" \",A3)", "=FIND(\",\",A6)", "=MID(A6,FIND(\";\",A6)+1,99)",
        "=SUBSTITUTE(SUBSTITUTE(A6,\",\",\"\"),\";\",\"\")", "=UPPER(LEFT(A5,3))&LOWER(RIGHT(A5,3))", "=ROUND(A4,A3-5)&\"\"",
        "=FIXED(A4,A3)", "=DOLLAR(-A4,A3-2)", "=TEXT(A4,\"0.\"&REPT(\"0\",A3))", "=TEXT(A4*86400,\"0\")", "=TEXT(A4,\"m/d/yyyy h:mm AM/PM\")",
    ]
    domains = {"A1": pick("Hello, World", "naive cafe", "ALL CAPS here", "x", "Tab\tin", "o-o-o", "12abc", "The quick brown fox"),
               "A2": pick("o", ",", "a", "X", "e", " "), "A3": integer(1, 9), "A4": uni(-1e6, 1e6), "A5": pick(" padded  text ", "none", "  two  spaces  ", "tail "),
               "A6": pick("a,b;c,d", "1,2,3;4,5", "x;y;z", "one,two")}
    extra_rounds = [["set", "F!A4", v] for v in [0.1, 1e-7, 123456789012345, 0.000123456789012345, 99999.99999, 1e15, 1e16, 2.5, -0.5, 45000.999994, 1e300, 4.94e-24]]
    functions_case("functions-text", "text", "Text, formatting and number-to-text conversion over inputs that change one at a time.",
                   inputs, items, domains, 5)
    CASES["functions-text"]["steps"].extend(extra_rounds)


def functions_date():
    inputs = {"A1": 45000.75, "A2": 46000, "A3": 14, "A4": 1, "A5": 2024, "A6": 2, "A7": 29}
    items = [
        "=YEAR(A1)", "=MONTH(A1)", "=DAY(A1)", "=HOUR(A1)", "=MINUTE(A1)", "=SECOND(A1)", "=WEEKDAY(A1,2)", "=WEEKNUM(A1,21)",
        "=ISOWEEKNUM(A1)", "=DATE(A5,A6,A7)", "=DATE(A5,A6+A3,A7)", "=EDATE(A1,A3)", "=EOMONTH(A1,A3)", "=DAYS(A2,A1)", "=DAYS360(A1,A2)",
        "=DAYS360(A1,A2,TRUE)", "=YEARFRAC(A1,A2,0)", "=YEARFRAC(A1,A2,1)", "=YEARFRAC(A1,A2,2)", "=YEARFRAC(A1,A2,3)", "=YEARFRAC(A1,A2,4)",
        "=DATEDIF(A1,A2,\"y\")", "=DATEDIF(A1,A2,\"m\")", "=DATEDIF(A1,A2,\"d\")", "=DATEDIF(A1,A2,\"ym\")", "=DATEDIF(A1,A2,\"yd\")",
        "=DATEDIF(A1,A2,\"md\")", "=NETWORKDAYS(A1,A2)", "=NETWORKDAYS.INTL(A1,A2,11)", "=WORKDAY(A1,A3)", "=WORKDAY.INTL(A1,A3,\"0000011\")",
        "=TIME(13,A3,59)", "=TIMEVALUE(\"13:45:10\")+A1", "=DATEVALUE(\"2024-03-15\")-A1", "=TEXT(A1,\"yyyy-mm-dd hh:mm:ss\")",
        "=WEEKDAY(A1)", "=WEEKDAY(A1,3)", "=WEEKDAY(A2,11)", "=WEEKNUM(A1)", "=WEEKNUM(A1,2)", "=WEEKNUM(A2,16)", "=EDATE(A2,-A3)",
        "=EOMONTH(A2,-A3)", "=DATE(A5,A6,A7)-DATE(A5,1,1)", "=DAY(EOMONTH(DATE(A5,A6,1),0))", "=YEARFRAC(DATE(A5,A6,A7),A2,A4)",
        "=NETWORKDAYS(A1,A2,A1+10)", "=WORKDAY(A2,-A3,A2-5)", "=MOD(A1,1)*24", "=INT(A1)-INT(A2)", "=TEXT(A1,\"ddd dd mmm yy\")",
        "=HOUR(A1+A3/24)", "=MINUTE(A1+A3/1440)", "=SECOND(A1+A3/86400)", "=TIME(A3,A3*7,A3*11)", "=YEAR(A2)-YEAR(A1)",
        "=DATE(A5,A6,A7+A3*30)", "=DATE(A5+A3,A6,A7)", "=DAYS360(DATE(A5,A6,A7),A2)", "=DAYS360(A1,DATE(A5,A6,A7),TRUE)",
        "=DATEDIF(DATE(A5,A6,A7),A2+3000,\"md\")", "=ISOWEEKNUM(DATE(A5,1,A7))", "=A2-A1", "=TEXT(A2-A1,\"[h]:mm:ss\")",
    ]
    domains = {"A1": uni(36526, 47000), "A2": uni(47001, 55000, 0), "A3": integer(1, 40), "A4": pick(0, 1, 2, 3, 4), "A5": integer(1990, 2040),
               "A6": integer(1, 12), "A7": integer(1, 31)}
    functions_case("functions-date", "date", "Date and time functions over inputs that change one at a time.", inputs, items, domains, 6)


def functions_lookup():
    rng = random.Random("functions-lookup-data")
    inputs = {"F1": 6, "F2": 3}
    extra = {}
    for i in range(1, 13):
        extra[f"A{i}"] = i * 2
        extra[f"B{i}"] = "xyz"[i % 3] + str(i % 4)
        extra[f"C{i}"] = round(rng.uniform(0, 100), 2)
        extra[f"D{i}"] = rng.randint(1, 9)
    items = [
        "=IFNA(VLOOKUP(F1,A1:D12,3,FALSE),-1)", "=VLOOKUP(F1,A1:D12,2,TRUE)", "=HLOOKUP(A1,A1:D12,F2,FALSE)",
        "=XLOOKUP(F1,A1:A12,C1:C12,\"none\",0,1)", "=XLOOKUP(F1,A1:A12,C1:C12,\"none\",-1)", "=XLOOKUP(F1,A1:A12,C1:C12,\"none\",1)",
        "=XLOOKUP(F1,A1:A12,C1:C12,\"none\",0,2)", "=IFNA(MATCH(F1,A1:A12,0),-1)", "=MATCH(F1,A1:A12,1)", "=IFNA(XMATCH(F1,A1:A12,0),-1)",
        "=XMATCH(F1,A1:A12,-1)", "=XMATCH(F1,A1:A12,1,-1)", "=INDEX(A1:D12,F2,3)", "=LOOKUP(F1,A1:A12,C1:C12)", "=SUM(CHOOSEROWS(A1:D12,F2))",
        "=SUM(CHOOSECOLS(C1:D12,1))", "=SUM(TAKE(C1:D12,F2))", "=SUM(DROP(C1:D12,F2))", "=INDEX(SORT(A1:D12,3,-1),F2,3)",
        "=INDEX(SORTBY(A1:A12,C1:C12,-1),F2)", "=SUM(FILTER(C1:C12,A1:A12>F1,0))", "=TEXTJOIN(\",\",TRUE,UNIQUE(B1:B12))",
        "=SUM(SEQUENCE(F2,3))", "=SUM(VSTACK(C1:C3,D1:D3))*F2", "=SUM(HSTACK(C1:C3,D1:D3))-F1", "=INDEX(WRAPROWS(C1:C12,F2),2,1)",
        "=INDEX(WRAPCOLS(C1:C12,4),F2,2)", "=INDEX(TOCOL(C1:D12),F1)", "=INDEX(TOROW(C1:D12),F1)", "=SUM(EXPAND(C1:C3,F2+3,2,0))",
        "=SUM(MAP(C1:C12,LAMBDA(x,x*F2)))", "=REDUCE(0,C1:C12,LAMBDA(a,x,a+x*F2))", "=INDEX(SCAN(0,C1:C12,LAMBDA(a,x,a+x)),F1)",
        "=SUM(BYROW(C1:D12,LAMBDA(r,MAX(r))))", "=SUM(BYCOL(C1:D12,LAMBDA(c,MIN(c))))", "=SUM(MAKEARRAY(F2,2,LAMBDA(r,c,r*c+F1)))",
        "=LET(k,F1,v,XLOOKUP(k,A1:A12,C1:C12,0),v*F2)", "=SUM(TRANSPOSE(C1:C12)*F2)", "=SUM(MUNIT(F2))", "=INDEX(MMULT(C1:D2,C3:D4),1,2)",
        "=SUM(XLOOKUP(F2*2,A1:A12,C1:C12):XLOOKUP(F1,A1:A12,C1:C12,C12,-1))", "=SUM(INDEX(C1:C12,F2):INDEX(C1:C12,F2+3))",
        "=COUNT(OFFSET(C1,F2,0,4,2))", "=SUMIFS(C1:C12,A1:A12,\">\"&F1,D1:D12,\">3\")", "=COUNTIFS(B1:B12,\"x*\",A1:A12,\"<=\"&F1)",
        "=AVERAGEIF(A1:A12,\"<\"&F1,C1:C12)", "=IFERROR(MAXIFS(C1:C12,D1:D12,F2),0)", "=IFERROR(MINIFS(C1:C12,D1:D12,\">\"&F2),0)",
        "=SUMPRODUCT((A1:A12>F1)*(D1:D12>F2)*C1:C12)", "=LARGE(C1:C12,F2)", "=SMALL(C1:C12,F2)", "=RANK.EQ(INDEX(C1:C12,F2),C1:C12)",
        "=PERCENTILE.INC(C1:C12,F2/10)", "=INDEX(FREQUENCY(C1:C12,{25,50,75}),F2)", "=TEXTJOIN(\";\",TRUE,SORT(UNIQUE(D1:D12)))",
        "=ROWS(FILTER(A1:D12,D1:D12>=F2,\"\"))", "=COLUMNS(TAKE(A1:D12,,F2))", "=INDEX(DROP(A1:D12,F2,1),1,1)", "=XLOOKUP(\"z*\",B1:B12,C1:C12,\"none\",2)",
        "=IFNA(VLOOKUP(\"y\"&MOD(F1,4),B1:C12,2,FALSE),-1)", "=AGGREGATE(15,6,C1:C12/(D1:D12>F2),1)",
    ]
    domains = {"F1": integer(0, 26), "F2": integer(1, 6), "C4": uni(0, 100, 2), "D7": integer(1, 9), "A6": integer(1, 30), "B3": pick("x1", "y2", "z3", "x0")}
    functions_case("functions-lookup", "lookup", "Lookup and dynamic-array functions over a data block and selectors that change one at a time.",
                   inputs, items, domains, 6, extra)


def functions_compat():
    rng = random.Random("functions-compat-data")
    inputs = {"A1": 1.5, "A2": 1, "A3": 2, "A4": 0.3, "A5": 20, "A6": 7, "A7": "Hello, World", "A8": 3}
    extra = {"K1": "Kind", "L1": "Qty", "M1": "Price", "K14": "Kind", "L14": "Qty", "K15": "a", "L15": ">2"}
    for i in range(1, 13):
        extra[f"D{i}"] = round(rng.uniform(0.5, 9.5), 3)
        extra[f"E{i}"] = round(rng.uniform(1, 20), 3)
        extra[f"K{i + 1}"] = "abc"[i % 3]
        extra[f"L{i + 1}"] = rng.randint(1, 9)
        extra[f"M{i + 1}"] = round(rng.uniform(1, 50), 2)
    items = [
        "=ISBLANK(B1)", "=ISBLANK(A1)", "=ISERR(1/A8)", "=ISERR(A1/(A8-A8))", "=ISNA(MATCH(A8,D1:D12,0))", "=ISNONTEXT(A7)", "=ISNONTEXT(A1)",
        "=ISREF(A1)", "=ISREF(A1+1)", "=ISEVEN(A8)", "=ISODD(A8)", "=NOT(A1>A2)", "=IF(TRUE(),A1,A2)", "=IF(FALSE(),A1,A2)", "=IFNA(NA(),A8)",
        "=ERROR.TYPE(1/(A8-A8))", "=ERROR.TYPE(NA())", "=IFERROR(ERROR.TYPE(A1),-1)", "=STDEV(D1:D12)", "=STDEVP(D1:D12)", "=VAR(D1:D12)",
        "=VARP(D1:D12)", "=VARPA(D1:D12)", "=STDEVPA(D1:D12)", "=AVERAGEA(D1:D12)", "=MAXA(D1:D12)", "=MINA(D1:D12)", "=MODE(ROUND(D1:D12,0))",
        "=SUM(MODE.MULT(ROUND(D1:D12,0)))", "=PERCENTILE(D1:D12,A4)", "=PERCENTRANK(D1:D12,A1+2)", "=QUARTILE(D1:D12,1)", "=RANK(D3,D1:D12)",
        "=COVAR(D1:D12,E1:E12)", "=FORECAST(A1,E1:E12,D1:D12)", "=FTEST(D1:D12,E1:E12)", "=TTEST(D1:D12,E1:E12,2,2)", "=ZTEST(D1:D12,A2,A3)",
        "=CHITEST(D1:D6,E1:E6)", "=CONFIDENCE(0.05,A3,A5)", "=CRITBINOM(A5,A4,0.5)", "=EXPONDIST(A1,A3,TRUE)", "=HYPGEOMDIST(3,A6,A5,50)",
        "=LOGINV(A4,A2,A3)", "=LOGNORMDIST(A1,A2,A3)", "=NORMDIST(A1,A2,A3,TRUE)", "=NORMINV(A4,A2,A3)", "=NORMSDIST(A1)", "=NORMSINV(A4)",
        "=DSUM(K1:M13,\"Price\",K14:L15)", "=DAVERAGE(K1:M13,\"Price\",K14:L15)", "=DCOUNT(K1:M13,\"Qty\",K14:L15)", "=DCOUNTA(K1:M13,\"Kind\",K14:L15)",
        "=IFERROR(DGET(K1:M13,\"Price\",K14:L15),\"many\")", "=DMAX(K1:M13,\"Price\",K14:L15)", "=DMIN(K1:M13,\"Price\",K14:L15)",
        "=DPRODUCT(K1:M13,\"Qty\",K14:L15)", "=IFERROR(DSTDEV(K1:M13,\"Price\",K14:L15),0)", "=IFERROR(DSTDEVP(K1:M13,\"Price\",K14:L15),0)",
        "=IFERROR(DVAR(K1:M13,\"Price\",K14:L15),0)", "=IFERROR(DVARP(K1:M13,\"Price\",K14:L15),0)", "=FINDB(\"o\",A7)", "=LEFTB(A7,A8)", "=MIDB(A7,A8,4)",
        "=REPLACEB(A7,2,A8,\"xy\")", "=RIGHTB(A7,A8)", "=SEARCHB(\"O\",A7)", "=BAHTTEXT(A5+A1)", "=ENCODEURL(A7)", "=REGEXTEST(A7,\"o.+o\")",
        "=IFNA(REGEXEXTRACT(A7,\"[A-Z]\\w+\"),\"none\")", "=REGEXREPLACE(A7,\"[aeiou]\",\"_\")", "=PERCENTOF(L2:L5,L2:L13)", "=SUM(TRIMRANGE(L1:L40))",
        "=HYPERLINK(\"https://example.invalid/\"&A8,A7)", "=CEILING(A1,A4)", "=FLOOR(A1,A4)", "=BETADIST(A4,A1+1,A3)", "=BETAINV(A4,A1+1,A3)",
        "=BINOMDIST(A6,A5,A4,TRUE)", "=CHIDIST(A1,A8)", "=CHIINV(A4,A8)", "=FDIST(A1,A8,A5)", "=FINV(A4,A8,A5)", "=GAMMADIST(A1,A3,A2+1,TRUE)",
        "=GAMMAINV(A4,A3,A2+1)", "=NEGBINOMDIST(A6,A5,A4)", "=POISSON(A6,A3,TRUE)", "=TDIST(A1,A8,2)", "=TINV(A4,A8)", "=WEIBULL(A1,A3,A2+1,TRUE)",
        "=N(A7)+N(A1)", "=TYPE(A7)+TYPE(A1)+TYPE(D1:D2)", "=ISFORMULA(H1)", "=ISLOGICAL(A1>1)", "=ISTEXT(A7)", "=ISNUMBER(A1)", "=ISERROR(NA())",
    ]
    domains = {"A1": uni(0.05, 6), "A2": uni(-2, 2), "A3": uni(0.2, 5), "A4": uni(0.001, 0.999), "A5": integer(8, 60), "A6": integer(0, 8),
               "A7": pick("Hello, World", "ALL CAPS here", "o-o-o", "12abc", "The quick brown fox"), "A8": integer(1, 9), "D3": uni(0.5, 9.5, 3),
               "E7": uni(1, 20, 3), "L4": integer(1, 9), "M6": uni(1, 50, 2), "L15": pick(">2", ">5", "<4", ">=1")}
    functions_case("functions-compat", "compatibility", "Information and logical functions, the pre-2010 statistical names, database functions, "
                   "byte and regular-expression text functions over inputs that change one at a time.", inputs, items, domains, 3, extra)


ALL = [missing_sheet, manual_sheets, manual_names, manual_spills, manual_iteration, manual_range_ops, countblank_blocks, legacy_arrays, async_xll, rtd, manual_entry, ref3d_cases, sheet_quotes, iteration_reader, iteration_two_circles, iteration_two_circles_sheets, iteration_accumulate, iteration_generated, iteration_dynamic_readers, iteration_state_text, functions_compat, chain_long, diamond_fan, cross_sheet, names, tables, spills, dynamic_refs, conditional, whole_column, manual_calc, iteration,
       volatile, data_table_authored, data_table, structure_refs, fill_sort_copy, edit_types, edit_number_limits, sheet_refs, sheet_names, functions_financial, functions_statistical, functions_engineering, functions_math, functions_text,
       functions_date, functions_lookup]


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))
    only = set(sys.argv[2:])
    for build in ALL:
        build()
    for name, doc in CASES.items():
        if only and name not in only:
            continue
        directory = os.path.join(out, name)
        os.makedirs(directory, exist_ok=True)
        text = json.dumps(doc, indent=1, ensure_ascii=True) + "\n"
        path = os.path.join(directory, "scenario.json")
        old = None
        if os.path.exists(path):
            with open(path, "r", encoding="utf-8", newline="") as handle:
                old = handle.read()
        if old != text:
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                handle.write(text)
        formulas_count = 0
        for sheet in doc["workbook"]["sheets"]:
            formulas_count += sum(1 for v in sheet.get("cells", {}).values() if isinstance(v, str) and v.startswith("="))
        print(f"{name}: {len(doc['steps'])} steps, {formulas_count} authored formulas{'' if old == text else ' (written)'}")


if __name__ == "__main__":
    main()
