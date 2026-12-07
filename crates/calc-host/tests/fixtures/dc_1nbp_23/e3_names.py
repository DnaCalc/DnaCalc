"""Answer 17 E3/E7 value questions through Touchstone sheet cases (dc-1nbp.23)."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[5] / "tools/excel-service/touchstone"))
import client, protocol

FORMULAS = [
    "=Box.Input",
    "=LET(Input,100,Input+Box.Input)",
    "=LAMBDA(Input,Input+Box.Input)(100)",
    "=Box.Input+SUM(1,2)",
    '="Box.Input"',
    "=Input",
    "=Sheet1!Box.Input",
    "=Sheet2!Box.Input",
]
def probes(sheet):
    return [{"at": f"{sheet}!H{i+1}", "formula": f} for i, f in enumerate(FORMULAS)]

sheets = [{"name": "Sheet1", "cells": {}}, {"name": "Sheet2", "cells": {}}]
cases = [
    # E3: workbook Box.Input=11, Input=19, Sheet2-local Box.Input=29
    protocol.sheet_case(sheets, probes("Sheet1") + probes("Sheet2"),
                        {"Box.Input": "=11", "Input": "=19", "Sheet2!Box.Input": "=29"}),
    # E7 array name: =Box.Array spills
    protocol.sheet_case(sheets, [{"at": "Sheet1!C1", "formula": "=Box.Array"},
                                 {"at": "Sheet1!F1", "formula": "=ROWS(Box.Array)*10+COLUMNS(Box.Array)"},
                                 {"at": "Sheet1!G1", "formula": "=SUM(Box.Array)"}],
                        {"Box.Array": "=SEQUENCE(2,2)"}),
    # E7 named cycle, iteration off
    protocol.sheet_case(sheets, [{"at": "Sheet1!C1", "formula": "=Box.A"},
                                 {"at": "Sheet1!D1", "formula": "=Box.B"}],
                        {"Box.A": "=Box.B+1", "Box.B": "=Box.A/2"}),
]
conn = client.Connection.open(name="pt10-e3", reconnect=True)
conn.wait_hello()
groups = [{"f": "_CASE", "k": "L", "n": 1, "v": [c["value"]]} for c in cases]
pending = conn.submit_groups(groups, priority="interactive")
letters, values = pending.raw(timeout=300)
out = {"cases": [c["value"] for c in cases], "letters": letters, "values": values,
       "env_ids": sorted(pending.env_ids), "envs": {k: conn.envs.get(k) for k in pending.env_ids}}
json.dump(out, open(sys.argv[1], "w"), indent=1)
for case, l, v in zip(cases, letters, values):
    print(l)
    for p, a in zip(case["value"]["probes"], v.get("probes", []) if isinstance(v, dict) else []):
        print(" ", p["at"], p["formula"], "->", json.dumps(a)[:200])
    if not isinstance(v, dict) or "probes" not in v:
        print("  ", json.dumps(v)[:400])
conn.close()
