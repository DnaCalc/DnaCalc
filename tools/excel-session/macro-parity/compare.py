"""Compare the state saved after an authored macro with the state saved by Excel."""

import argparse
import csv
import hashlib
import importlib.util
import json
import re
import xml.etree.ElementTree as ET
import zipfile
from collections import Counter
from decimal import Decimal
from functools import cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("excel_conversion", HERE.parent / "xls-conversion-compare.py")
PACKAGE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PACKAGE)
M = PACKAGE.M

# Built-in spellings used in the authored cases that Excel can encode by index or by code.
FORMATS = {"builtin:0": "General", "builtin:2": "0.00", "builtin:49": "@"}
STYLE_PARTS = {"fontId": "font", "fillId": "fill", "borderId": "border"}
TRUE = {"1", "true"}


def normalize_tree(node):
    """Use a stable property order for style components and normalize empty attributes."""
    if node is None:
        return None
    tag = node["tag"].rsplit("}", 1)[-1]
    attrs = dict(node["attributes"])
    if "rgb" in attrs:
        attrs["rgb"] = attrs["rgb"].upper()[-6:]
    if "tint" in attrs:
        tint = Decimal(attrs["tint"])
        if tint:
            attrs["tint"] = tint.normalize().to_eng_string()
        else:
            del attrs["tint"]
    if tag in {"b", "i", "strike", "wrapText", "locked", "hidden"}:
        attrs.setdefault("val", "1")
    if tag == "u":
        attrs.setdefault("val", "single")
    children = [normalize_tree(child) for child in node["children"]]
    if tag in {"font", "border", "dxf", "xf"}:
        children.sort(key=lambda child: child[0])
    return [tag, attrs, node["text"], children]


def comparable_style(style, number_format):
    result = {name: normalize_tree(style[index]) for index, name in STYLE_PARTS.items()}
    result["number_format"] = FORMATS.get(number_format, number_format)
    for child in style["children"]:
        if child["tag"] == M + "alignment":
            attrs = child["attributes"]
            result["alignment"] = {
                name: (value in TRUE if name in {"wrapText", "shrinkToFit", "justifyLastLine"} else value)
                for name, value in attrs.items()
                if value not in {"0", "false", "general", "bottom"}
            }
        if child["tag"] == M + "protection":
            attrs = child["attributes"]
            result["cell_protection"] = [attrs.get("locked", "1") in TRUE, attrs.get("hidden", "0") in TRUE]
    result.setdefault("alignment", {})
    result.setdefault("cell_protection", [True, False])
    return result


def protection(properties, defaults):
    if properties is None:
        return None
    return {
        "options": {key: value for key, default in defaults.items()
                    if (value := properties["attributes"].get(key, "1" if default else "0") in TRUE) != default},
        "password_present": properties["password_present"],
    }


def lexical_size(text):
    return str(Decimal(text).normalize()) if text is not None else None


def saved_formula(address, cell, shared):
    source, attrs = cell["formula"], cell["formula_attributes"]
    if attrs.get("t") != "shared":
        return [source, attrs]
    if source:
        return [source, {}]
    # The only repeatable seed formulas in this packet are products in the same column.
    # Fail explicitly if a future fixture adds other shared-formula syntax.
    master, formula = shared[attrs["si"]]
    base_col, base_row = re.fullmatch(r"([A-Z]+)(\d+)", master).groups()
    col, row = re.fullmatch(r"([A-Z]+)(\d+)", address).groups()
    match = re.fullmatch(r"([A-Z]+)(\d+)\*([A-Z]+)(\d+)", formula)
    if col != base_col or match is None:
        raise ValueError(f"{address}: unsupported shared formula {formula!r} from {master}")
    left, first, right, second = match.groups()
    offset = int(row) - int(base_row)
    return [f"{left}{int(first) + offset}*{right}{int(second) + offset}", {}]


@cache
def snapshot(path):
    book = PACKAGE.package(path.read_bytes())
    # Resolve workbook defaults and CF colours with the same package reader's style component code.
    with zipfile.ZipFile(path) as parts:
        styles = ET.fromstring(parts.read("xl/styles.xml"))
        workbook = ET.fromstring(parts.read("xl/workbook.xml"))
    dxf = [normalize_tree(PACKAGE.tree(element)) for element in styles.findall(f"{M}dxfs/{M}dxf")]
    default_id = styles.find(f"{M}cellXfs/{M}xf").get("numFmtId", "0")
    default_style = comparable_style(PACKAGE.cell_styles(styles)[0], f"builtin:{default_id}")
    book_protection = workbook.find(M + "workbookProtection")
    facts = {
        "/workbook/sheet_order": [sheet["name"] for sheet in book["sheets"]],
        "/workbook/date1904": book["date1904"],
        "/workbook/names": book["names"],
        "/workbook/protection": None if book_protection is None else {
            "options": {key: book_protection.get(key, "0") in TRUE
                        for key in ("lockStructure", "lockWindows", "lockRevision")},
            "password_present": any(key in book_protection.attrib for key in
                                    ("workbookPassword", "workbookHashValue", "revisionsPassword", "revisionsHashValue")),
        },
    }
    for sheet in book["sheets"]:
        scope = "/sheets/" + sheet["name"]
        for feature in ("state", "merges", "filter_mode", "auto_filter", "sort_states", "drawings"):
            facts[f"{scope}/{feature}"] = sheet[feature]
        facts[f"{scope}/protection"] = protection(
            sheet["sheet_protection"], {
                "sheet": False, "objects": False, "scenarios": False,
                **dict.fromkeys(("formatCells", "formatColumns", "formatRows", "insertColumns", "insertRows",
                                "insertHyperlinks", "deleteColumns", "deleteRows", "sort",
                                "autoFilter", "pivotTables"), True),
                "selectLockedCells": False, "selectUnlockedCells": False,
            },
        )
        for row in sheet["row_properties"]:
            if row.get("customHeight") in TRUE:
                facts[f"{scope}/rows/{row['r']}/height"] = lexical_size(row["ht"])
            if row.get("hidden") in TRUE:
                facts[f"{scope}/rows/{row['r']}/hidden"] = True
        for (start, end, width), col in zip(sheet["columns"], sheet["column_properties"], strict=True):
            for column in range(int(start), int(end) + 1):
                if col.get("hidden") in TRUE:
                    facts[f"{scope}/columns/{column}/hidden"] = True
                if width is not None:
                    facts[f"{scope}/columns/{column}/width"] = lexical_size(width)
        for feature in ("conditional_formats", "validations"):
            entries = sheet[feature]
            for entry in entries:
                for rule in entry["children"]:
                    if (index := rule["attributes"].pop("dxfId", None)) is not None:
                        rule["format"] = dxf[int(index)]
            facts[f"{scope}/{feature}"] = entries
        shared = {
            cell["formula_attributes"]["si"]: (address, cell["formula"])
            for address, cell in sheet["cells"].items()
            if cell["formula"] and cell["formula_attributes"].get("t") == "shared"
        }
        for address, cell in sheet["cells"].items():
            coord = f"{scope}/cells/{address}"
            if cell["value"] is not None and (cell["type"] == "str" or cell["value"] != ""):
                value = cell["value"]
                if cell["type"] == "b":
                    value = value in TRUE
                facts[f"{coord}/value"] = [cell["type"], value]
            if cell["formula"] is not None:
                facts[f"{coord}/formula"] = saved_formula(address, cell, shared)
            style = comparable_style(cell["style_definition"], cell["number_format"])
            for component, value in style.items():
                if value != default_style[component]:
                    facts[f"{coord}/{component}"] = value
    return facts


def differences(excel, dna, excel_control, dna_control, results_row):
    # A no-macro save on each host controls for rewrites of the starting package. Compare the
    # final values for every property either macro changed, plus the designated Results row.
    changed = set()
    for saved, control in ((excel, excel_control), (dna, dna_control)):
        changed.update(path for path in saved.keys() | control.keys() if saved.get(path) != control.get(path))
    pattern = re.compile(rf"^/sheets/Results/cells/[A-D]{results_row}/")
    changed.update(path for path in excel.keys() | dna.keys() if pattern.match(path))
    return [{"path": key, "excel": excel.get(key), "dnacalc": dna.get(key)}
            for key in sorted(changed) if excel.get(key) != dna.get(key)]


def receipt(folder, source_hash):
    path = folder / "run.json"
    if not path.is_file():
        return None
    record = json.loads(path.read_text(encoding="utf-8-sig"))
    if source_hash != record.get("input_sha256"):
        raise ValueError(f"{path}: starting workbook hash mismatch")
    if record.get("saved_sha256"):
        saved = folder / "saved.xlsm"
        if hashlib.sha256(saved.read_bytes()).hexdigest() != record["saved_sha256"]:
            raise ValueError(f"{saved}: saved workbook hash mismatch")
    return record


def excel_outcome(record):
    if record is None:
        return "awaiting Excel capture"
    if record["application"] != "Microsoft Excel" or not all(record["excel"].get(x) for x in ("version", "build")):
        raise ValueError("Excel version/build missing from capture")
    if record["status"] != "complete" or not record.get("saved_sha256"):
        detail = record.get("error") or record.get("save_error") or "no saved workbook"
        return f"Excel {record['stage']} failed: {detail}"
    return None


def attempt(case, dna_path, excel_path):
    group, macro, row = (case[field] for field in ("group", "macro", "results_row"))
    dna = dna_path / f"{group}--{macro}"
    excel = excel_path / f"{group}--{macro}"
    dna_control = dna_path / f"{group}--baseline"
    excel_control = excel_path / f"{group}--baseline"
    source_hash = case["input_sha256"]
    run = receipt(dna, source_hash)
    if run is None:
        return "failed", "DNA Calc run missing", []
    invocation = run.get("invocation", {})
    outcome = invocation.get("outcome", {})
    kind = outcome.get("kind")
    if kind == "refused":
        return "refused", outcome["reason"], []
    if kind == "not-available-here":
        return "refused", f"{outcome['member']} requires {outcome['need']}", []
    if invocation.get("denials"):
        return "refused", json.dumps(invocation["denials"], ensure_ascii=False), []
    if run["exit"] != 0 or kind != "success" or not run.get("saved_sha256"):
        detail = outcome.get("description") or outcome.get("reason") or run.get("error") or kind or "no saved workbook"
        if "number" in outcome:
            detail = f"VBA error {outcome['number']}: {detail}"
        return "failed", f"DNA Calc {detail}", []

    error = excel_outcome(receipt(excel, source_hash))
    if error:
        return "failed", error, []
    error = excel_outcome(receipt(excel_control, source_hash))
    if error:
        return "failed", f"Control: {error}", []
    control = receipt(dna_control, source_hash)
    if not control or control["exit"] != 0 or not control.get("saved_sha256"):
        return "failed", "DNA Calc no-macro control failed", []

    expected, actual, expected_control, actual_control = (
        snapshot(folder / "saved.xlsm") for folder in (excel, dna, excel_control, dna_control)
    )
    if not any(f"/sheets/Results/cells/{column}{row}/value" in expected for column in "BCD"):
        return "failed", "Excel save has no macro readback in the expected Results row", []
    diff = differences(expected, actual, expected_control, actual_control, row)
    summary = ", ".join(item["path"] for item in diff[:4])
    if len(diff) > 4:
        summary += f" (+{len(diff) - 4})"
    return ("different", summary, diff) if diff else ("same", "", [])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packet", type=Path)
    parser.add_argument("dna", type=Path)
    parser.add_argument("excel", type=Path)
    parser.add_argument("output", type=Path, help="directory for status.tsv and differences.json")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with (args.packet / "cases.tsv").open(encoding="ascii") as stream:
        cases = list(csv.DictReader(stream, delimiter="\t"))
    report = {}
    counts = Counter()
    with (args.output / "status.tsv").open("w", newline="", encoding="utf-8") as stream:
        out = csv.writer(stream, delimiter="\t", lineterminator="\n")
        out.writerow(["group", "macro", "status", "vm3", "jit", "vm3_detail", "jit_detail"])
        for case in cases:
            results = {}
            for backend in ("vm3", "jit"):
                try:
                    results[backend] = attempt(case, args.dna / backend, args.excel)
                except (KeyError, OSError, ValueError, zipfile.BadZipFile, ET.ParseError) as error:
                    results[backend] = ("failed", str(error), [])
            vm3, jit = results["vm3"], results["jit"]
            statuses = {vm3[0], jit[0]}
            if "different" in statuses:
                status = "different"
            elif any(r[0] == "failed" and r[1] != "awaiting Excel capture" for r in results.values()):
                status = "failed"
            elif "refused" in statuses:
                status = "refused"
            else:
                status = vm3[0]
            key = f"{case['group']}--{case['macro']}"
            report[key] = {backend: diff for backend, (_, _, diff) in results.items() if diff}
            counts[status] += 1
            out.writerow([case["group"], case["macro"], status, vm3[0], jit[0],
                          " ".join(vm3[1].split()), " ".join(jit[1].split())])
    (args.output / "differences.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(", ".join(f"{key} {counts[key]}" for key in ("same", "different", "refused", "failed")))


if __name__ == "__main__":
    main()
