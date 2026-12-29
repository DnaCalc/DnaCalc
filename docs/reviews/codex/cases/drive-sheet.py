"""Compare the destination of one model edit with two independent worksheet readers."""

import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

import xlsxwriter


def trial(folder, target):
    first = "Jan '26"
    with xlsxwriter.Workbook(folder / "sales.xlsx") as book:
        totals = book.add_worksheet("Totals")
        for row, (name, amount) in enumerate([(first, 11), (target, 12)]):
            book.add_worksheet(name).write_number("A1", amount)
            quoted = name.replace("'", "''")
            totals.write_formula(row, 0, f"='{quoted}'!A1", None, "")
    cell = target + "!A1"
    case = folder / "sales.drive.json"
    case.write_text(json.dumps({
        "format": "dnacalc-drive/1", "case": "sales", "workbook": "sales.xlsx",
        "each": [["ramp", cell, 71, 1, 2], ["read", cell]],
        "whole": ["Totals!A1:A2", cell],
    }))
    expected = [11, 12, 12, 11, 71, 71]
    for route in ["model", "lib"]:
        out = folder / route
        subprocess.run([binaries / "model-drive", "run", case, "--route", route,
                        "--library", binaries / "libdnacalc.so", "--out", out], check=True)
        lines = (out / "sales.answers.tsv").read_text().splitlines()
        numbers = [line.split("\t")[2] for line in lines if not line.startswith("round ")]
        print(target, route, numbers, flush=True)
        assert numbers == ["n:" + struct.pack(">d", x).hex() for x in expected], (route, target, expected)


binaries = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug").resolve()
for target in ["Jan 26", "Jan ''26"]:
    with tempfile.TemporaryDirectory() as folder:
        trial(Path(folder), target)
