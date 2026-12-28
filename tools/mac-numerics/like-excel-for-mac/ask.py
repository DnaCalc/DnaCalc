#!/usr/bin/env python3
"""Asks a build of the test harness the questions of a table (`tools/mac-batch/excel-for-mac.tsv`) and writes its answers.

    ask.py PROGRAM TABLE.tsv ANSWERS.tsv [COLUMN]    COLUMN (mac_arm, mac_rosetta) prints how many answers are the same

All questions stand below each other on one sheet; each formula is a cell of its own.
"""

import collections
import json
import pathlib
import re
import subprocess
import sys
import tempfile


def lower(formula, down):
    """The formula with every reference that many rows lower; a name before a parenthesis is a function."""
    parts = re.split(r'("[^"]*")', formula)
    moved = (re.sub(r"\b([A-Z]{1,3})(\d+)\b(?!\()", lambda m: f"{m[1]}{int(m[2]) + down}", part) for part in parts[::2])
    return "".join(a + b for a, b in zip(moved, [*parts[1::2], ""]))


def main(program, table, out, column=None):
    header, *lines = pathlib.Path(table).read_text(encoding="utf-8").splitlines()
    names = header.split("\t")
    rows = [dict(zip(names, line.split("\t"))) for line in lines if line]
    cells, formulas, down = {}, [], 0
    for row in rows:
        formulas.append(lower(row["formula"], down))
        height = 1
        for cell in row["cells"].split():
            at, value = cell.split("=", 1)
            cells[lower(at, down)] = value
            height = max(height, int(re.sub(r"\D", "", at)))
        down += height
    with tempfile.TemporaryDirectory() as folder:
        batch = pathlib.Path(folder, "questions.json")
        layout = {"sheets": [{"name": "D", "cells": cells}], "names": {}}
        batch.write_text(json.dumps({"layouts": {"d": layout}, "cases": [{"formula": f} for f in formulas]}), encoding="utf-8")
        said = subprocess.run([program, "cells", "ask", str(batch), "--ours", "--all"], capture_output=True, text=True, encoding="utf-8")
    given = {}
    for line in said.stdout.splitlines():
        if line.startswith("="):
            formula, *_, answer = line.split(" | ")
            bits = re.search(r"\[([0-9a-f]{16})\]", line)
            given[formula] = f"0x{bits[1]}" if bits else answer
    if not given:
        sys.exit(said.stdout + said.stderr)
    counts = collections.defaultdict(lambda: [0, 0])
    with open(out, "w", encoding="utf-8", newline="\n") as file:
        print("batch", "id", "function", "answer", sep="\t", file=file)
        for row, formula in zip(rows, formulas):
            answer = given.get(formula, "none")
            print(row.get("batch", ""), row["id"], row["function"], answer, sep="\t", file=file)
            if column and row[column]:
                for name in (row["function"], "all"):
                    counts[name][0] += answer == row[column]
                    counts[name][1] += 1
                if answer != row[column]:
                    print(f"{row.get('batch', '')} {row['id']}\t{row['formula']}\tExcel for Mac {row[column]}\there {answer}")
    for name, (same, asked) in counts.items():
        print(f"{name}\t{same} of {asked}")


main(*sys.argv[1:])
