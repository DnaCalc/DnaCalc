#!/usr/bin/env python3
"""Refresh the Handbook link map the Formula Explorer ships (fxi1 pick 14).

Reads the Handbook's machine index (https://handbook.dnacalc.com/api/index.json, or a local
file given as the first argument, such as an ExcelFunctionsHandbook checkout's
site/build/api/index.json) and writes crates/calc-skin/data/handbook-index.tsv: one line per
built-in function, `SURFACE_NAME<TAB>FUNCTION_ID<TAB>page URL`, sorted by name. Builds read only
the vendored file, so an offline build keeps working; run this script to pick up new pages.
"""
import json
import pathlib
import sys
import urllib.request

INDEX = "https://handbook.dnacalc.com/api/index.json"
OUT = pathlib.Path(__file__).resolve().parents[2] / "crates/calc-skin/data/handbook-index.tsv"


def main() -> int:
    source = sys.argv[1] if len(sys.argv) > 1 else INDEX
    if source.startswith("https://"):
        with urllib.request.urlopen(source, timeout=60) as response:
            index = json.load(response)
    else:
        index = json.loads(pathlib.Path(source).read_text(encoding="utf-8"))
    rows = []
    for row in index["rows"]:
        if row.get("entry_kind") != "built_in_function":
            continue
        name, ident, url = row["surface_name"], row["function_id"], row["url"]
        if not url.startswith("https://handbook.dnacalc.com/") or "\t" in name + ident + url:
            raise SystemExit(f"unexpected Handbook row: {row}")
        rows.append((name, ident, url))
    rows.sort()
    lines = ["# The Handbook's function pages, from " + INDEX + " (tools/site/refresh-handbook-index.py)."]
    lines += ["\t".join(row) for row in rows]
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"wrote {len(rows)} functions to {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
