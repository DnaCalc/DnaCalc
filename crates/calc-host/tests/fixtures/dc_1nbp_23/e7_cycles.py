"""Answer 17 E7 named-cycle controls through Touchstone sheet cases (dc-1nbp.23)."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[5] / "tools/excel-service/touchstone"))
import client, protocol
sheets = [{"name": "Sheet1", "cells": {}}]
def case(names, formulas):
    return protocol.sheet_case(sheets, [{"at": f"Sheet1!C{i+1}", "formula": f} for i, f in enumerate(formulas)], names)
cases = [
    case({"Box.Q": "=5", "Box.P": "=Box.Q+1"}, ["=Box.P", "=Box.Q"]),          # forward reference, defined in order
    case({"Box.P": "=Box.Q+1", "Box.Q": "=5"}, ["=Box.P", "=Box.Q"]),          # forward reference, user before definition
    case({"Box.B": "=Box.A/2", "Box.A": "=Box.B+1"}, ["=Box.A", "=Box.B"]),    # cycle, reverse order
    case({"Box.S": "=Box.S+1"}, ["=Box.S"]),                                   # self cycle
    case({"Plain.A": "=Plain.B+1", "Plain.B": "=2"}, ["=Plain.A"]),
    case({"Cyc": "=Sheet1!$A$1+1"}, ["=Cyc", "=ISERROR(Cyc)"]),               # name over an empty cell, control
    case({"NA": "=NB+1", "NB": "=NA/2"}, ["=NA", "=NB", "=ISERROR(NA)", "=ERROR.TYPE(NA)"]),  # undotted cycle
]
conn = client.Connection.open(name="pt10-e7", reconnect=True)
conn.wait_hello()
groups = [{"f": "_CASE", "k": "L", "n": 1, "v": [c["value"]]} for c in cases]
pending = conn.submit_groups(groups, priority="interactive")
letters, values = pending.raw(timeout=300)
json.dump({"cases": [c["value"] for c in cases], "letters": letters, "values": values,
           "env_ids": sorted(pending.env_ids), "envs": {k: conn.envs.get(k) for k in pending.env_ids}},
          open(sys.argv[1], "w"), indent=1)
for c, l, v in zip(cases, letters, values):
    print(l, json.dumps(c["value"]["names"]))
    for p, a in zip(c["value"]["probes"], v.get("probes", []) if isinstance(v, dict) else []):
        print("  ", p["formula"], "->", json.dumps(a)[:160])
    if not isinstance(v, dict) or "probes" not in v:
        print("  ", json.dumps(v)[:400])
conn.close()
