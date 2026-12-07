"""Named-cycle edges: untaken branches, LET, LAMBDA recursion (dc-1nbp.23)."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[5] / "tools/excel-service/touchstone"))
import client, protocol
sheets = [{"name": "Sheet1", "cells": {}}]
def case(names, formulas):
    return protocol.sheet_case(sheets, [{"at": f"Sheet1!C{i+1}", "formula": f} for i, f in enumerate(formulas)], names)
cases = [
    case({"X": "=IF(FALSE,X,1)"}, ["=X"]),
    case({"Y": "=IF(TRUE,1,Y)"}, ["=Y"]),
    case({"Z": "=LET(a,Z,1)"}, ["=Z"]),
    case({"Fact": "=LAMBDA(n,IF(n<2,1,n*Fact(n-1)))"}, ["=Fact(5)"]),
    case({"G": "=LAMBDA(x,G)"}, ["=ISERROR(G(1))", "=ERROR.TYPE(G(1))"]),
    case({"H": "=LAMBDA(x,x+H)"}, ["=H(1)"]),
    case({"K": "=Sheet1!$A$1+K"}, ["=K"]),
    case({"M": "=M"}, ["=M", "=IFERROR(M,7)"]),
    case({"Box.Input": "=11"}, ["=Sheet1!Box.Input"]),
    case({"Loc": "=Sheet1!$A$1+1"}, ["=Sheet1!Loc"]),
    case({"Rel": "=Sheet1!B1"}, ["=Sheet1!Rel"]),
]
conn = client.Connection.open(name="pt10-e7b", reconnect=True)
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
