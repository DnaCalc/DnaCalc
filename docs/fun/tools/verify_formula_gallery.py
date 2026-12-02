"""Ask Excel (through Touchstone) for every plate of docs/fun/formula-gallery.json.

    py -3 docs/fun/tools/verify_formula_gallery.py            compare Excel's answers with the file; exit 1 on a difference
    py -3 docs/fun/tools/verify_formula_gallery.py --write    record Excel's answers (`excel`, `expected`) in the file
    py -3 docs/fun/tools/verify_formula_gallery.py --only id1,id2

Each plate's formula is entered by Formula2 in cell B2 of an otherwise empty one-sheet workbook (a touchstone/1
sheet case, tools/excel-service/touchstone/PROTOCOL.md) and read back with its spill range. Nothing is saved.
`excel` is the typed value Excel returned: a number carries its binary64 bits; a spill carries its matrix.
`expected` is what a General-format cell shows for it (15 significant digits), for the placard.
Python standard library only.
"""
import argparse
import datetime
import json
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve()
ROOT = HERE.parents[3]
GALLERY = ROOT / "docs" / "fun" / "formula-gallery.json"
sys.path.insert(0, str(ROOT / "tools" / "excel-service"))
ENV_KEYS = ("engine", "file_version", "os", "date1904", "decimal_separator")      # what the answers can depend on


def compact(cell):
    """A typed Touchstone value as the file's compact cell: number, text, boolean, {"error"}, or None (blank)."""
    kind = cell["type"]
    if kind == "number":
        return struct.unpack(">d", bytes.fromhex(cell["bits"]))[0]
    if kind in ("text", "boolean"):
        return cell["value"]
    if kind == "error":
        return {"error": cell["code"]}
    if kind == "blank":
        return None
    raise ValueError("unexpected cell type %r" % (cell,))


def recorded(probe):
    value = probe["value"]
    out = {"type": value["type"]}
    if value["type"] == "number":
        out["value"] = compact(value)
        out["bits"] = value["bits"]
    elif value["type"] == "error":
        out["code"] = value["code"]
    elif value["type"] in ("text", "boolean"):
        out["value"] = value["value"]
    elif value["type"] != "blank":
        raise ValueError("unexpected value %r" % (value,))
    spill = probe.get("spill")
    if spill:
        out["spill"] = {"rows": spill["rows"], "cols": spill["cols"],
                        "values": [[compact(c) for c in row] for row in spill["values"]]}
    return out


def shown(cell):
    """What a General-format cell shows: 15 significant digits for a number."""
    if cell is None:
        return ""
    if isinstance(cell, bool):
        return "TRUE" if cell else "FALSE"
    if isinstance(cell, dict):
        return cell["error"]
    if isinstance(cell, str):
        return cell
    if cell == 0:
        return "0"
    text = "%.15g" % cell
    if "e" in text:
        mantissa, exponent = text.split("e")
        text = "%sE%s%02d" % (mantissa, exponent[0], abs(int(exponent)))
    return text


def expected_of(excel):
    if "spill" in excel:
        return [[shown(c) for c in row] for row in excel["spill"]["values"]]
    if excel["type"] == "error":
        return excel["code"]
    return shown(excel.get("value"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--only", default="")
    parser.add_argument("--file", type=Path, default=GALLERY)
    args = parser.parse_args()
    from client import Client, sheet_case

    gallery = json.loads(args.file.read_text(encoding="utf-8"))
    only = {x for x in args.only.split(",") if x}
    plates = [p for p in gallery["plates"] if not only or p["id"] in only]
    ids = [p["id"] for p in gallery["plates"]]
    if len(set(ids)) != len(ids):
        sys.exit("duplicate plate ids")
    categories = {c["id"] for c in gallery["categories"]}
    for p in gallery["plates"]:
        if p["category"] not in categories:
            sys.exit("plate %s: unknown category %s" % (p["id"], p["category"]))

    client = Client(timeout=300)
    sock = client._socket()
    if sock is None:
        sys.exit("no Touchstone socket")
    envs, differ, failed = set(), [], []
    for plate in plates:
        case = [[sheet_case([{"name": "Sheet1", "cells": {}}], [{"at": "Sheet1!B2", "formula": plate["formula"]}])]]
        answer = None
        for attempt in (1, 2):                      # one retry: a cold worker can miss its first deadline
            try:
                pending = sock.submit_rows("_CASE", case, priority="interactive")
                reply = pending.result(timeout=300)
                envs.update(pending.env_ids)
                answer = reply["rows"][0]
                break
            except Exception as why:                # noqa: BLE001 (report and count it)
                print("%-28s attempt %d: %s" % (plate["id"], attempt, why), flush=True)
        if answer is None or answer.get("type") != "sheet_case" or "refused" in answer["probes"][0]:
            failed.append(plate["id"])
            print("%-28s NO ANSWER %s" % (plate["id"], json.dumps(answer)[:300]), flush=True)
            continue
        excel = recorded(answer["probes"][0])
        expected = expected_of(excel)
        same = plate.get("excel") == excel and plate.get("expected") == expected
        if not same:
            differ.append(plate["id"])
        print("%-28s %s %s" % (plate["id"], "same  " if same else "DIFFER", json.dumps(expected, ensure_ascii=False)[:150]), flush=True)
        if args.write:
            plate["excel"], plate["expected"] = excel, expected
    if args.write:
        known = getattr(sock, "envs", {}) or {}
        gallery["verified"] = {
            "by": "Touchstone sheet case (Formula2 in Sheet1!B2 of an empty workbook), docs/fun/tools/verify_formula_gallery.py",
            "date": datetime.date.today().isoformat(),
            "plates": len(plates) - len(failed),
            "environments": {e: {k: ((known.get(e) or {}).get("env") or {}).get(k) for k in ENV_KEYS} for e in sorted(envs)},
        }
        args.file.write_text(json.dumps(gallery, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print("plates %d, differ %d, no answer %d" % (len(plates), len(differ), len(failed)))
    if failed or (differ and not args.write):
        print("differ:", differ, "no answer:", failed)
        sys.exit(1)


if __name__ == "__main__":
    main()
