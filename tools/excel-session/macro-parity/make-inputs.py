"""Build the parity packet using calc-doc's source-only .xlsm writer."""
import argparse
import csv
import hashlib
import re
import shutil
import tempfile
import zipfile
from pathlib import Path
from subprocess import run
from xml.sax.saxutils import escape

HERE = Path(__file__).resolve().parent
DATA = [
    ["Part", "Qty", "Rate", "Total", "Region"],
    ["Small bolt", 3, 2.5, ("B2*C2", 7.5), "West"],
    ["Long bolt", 1, 4.75, ("B3*C3", 4.75), "West"],
    ["Large nut", 8, 1.25, ("B4*C4", 10), "North"],
    ["Flat washer", 5, 0.5, ("B5*C5", 2.5), "West"],
    ["Lock washer", 2, 0.75, ("B6*C6", 1.5), "North"],
]


def sheet_data(rows):
    records = []
    for row, values in enumerate(rows, 1):
        cells = []
        for column, value in zip("ABCDEFGHIJKLMNOPQRSTUVWXYZ", values, strict=False):
            cell = f"{column}{row}"
            if isinstance(value, str):
                cells.append(f'<c r="{cell}" t="inlineStr"><is><t>{escape(value)}</t></is></c>')
            elif isinstance(value, tuple):
                formula, cached = value
                cells.append(f'<c r="{cell}"><f>{escape(formula)}</f><v>{cached}</v></c>')
            else:
                cells.append(f'<c r="{cell}"><v>{value}</v></c>')
        records.append(f'<row r="{row}">{"".join(cells)}</row>')
    return f'<sheetData>{"".join(records)}</sheetData>'


def seed(source, output, cases):
    replacements = {
        "xl/worksheets/sheet1.xml": ("<sheetData/>", sheet_data(DATA)),
        "xl/worksheets/sheet2.xml": (
            "<sheetData/>",
            sheet_data([["Macro", "Readback 1", "Readback 2", "Readback 3"]] + [[case] for case in cases]),
        ),
        "xl/worksheets/sheet3.xml": ("<sheetData/>", sheet_data([["Spare stock"], [42]])),
    }
    theme_part = "xl/theme/theme1.xml"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme"
    replacements["[Content_Types].xml"] = (
        "</Types>",
        f'<Override PartName="/{theme_part}" '
        'ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/></Types>',
    )
    replacements["xl/_rels/workbook.xml.rels"] = (
        "</Relationships>",
        f'<Relationship Id="rIdTheme" Type="{rel}" Target="theme/theme1.xml"/></Relationships>',
    )
    if output.stem == "dates1904":
        replacements["xl/workbook.xml"] = ("<workbookPr ", '<workbookPr date1904="1" ')
    with zipfile.ZipFile(source) as original, zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as packet:
        for member in original.namelist():
            content = original.read(member)
            if member in replacements:
                before, after = replacements[member]
                xml = content.decode("utf-8")
                if xml.count(before) != 1:
                    raise ValueError(f"{member} changed in the source workbook writer")
                content = xml.replace(before, after).encode("utf-8")
            packet.writestr(zipfile.ZipInfo(member), content, compress_type=zipfile.ZIP_DEFLATED)
        packet.writestr(zipfile.ZipInfo(theme_part), (HERE / "theme.xml").read_bytes(),
                        compress_type=zipfile.ZIP_DEFLATED)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("generator", type=Path, help="built macro_parity_inputs example executable")
    parser.add_argument("output", type=Path, help="new packet directory")
    args = parser.parse_args()
    args.output.mkdir()
    with tempfile.TemporaryDirectory() as directory:
        temp = Path(directory)
        sources = temp / "sources"
        sources.mkdir()
        common = (HERE / "observe.vba").read_text(encoding="ascii")
        groups = {}
        for module in sorted(HERE.glob("*.bas")):
            source = module.read_text(encoding="ascii")
            cases = re.findall(r"^Public Sub (\w+)\(\)\n(.*?)^End Sub$", source, re.M | re.S)
            for row, (name, body) in enumerate(cases, 2):
                observations = re.findall(r"^\s*Observe (\d+), [1-3], ", body, re.M)
                if set(observations) != {str(row)}:
                    raise ValueError(f"{name} must record its own Results row {row}")
            groups[module.stem] = [name for name, _ in cases]
            (sources / module.name).write_text(source + "\n" + common, encoding="ascii")
        run([args.generator.resolve(), sources, temp / "unseeded"], check=True)
        with (args.output / "cases.tsv").open("w", newline="", encoding="ascii") as stream:
            cases = csv.writer(stream, delimiter="\t", lineterminator="\n")
            cases.writerow(["group", "macro", "results_row", "input_sha256"])
            for group, macros in groups.items():
                target = args.output / f"{group}.xlsm"
                seed(temp / "unseeded" / target.name, target, macros)
                digest = hashlib.sha256(target.read_bytes()).hexdigest()
                cases.writerows((group, macro, row, digest) for row, macro in enumerate(macros, 2))
    (args.output / "stock.txt").write_bytes(b"Incoming stock record\r\n")
    shutil.copyfile(HERE / "excel-job.ps1", args.output / "excel-job.ps1")


if __name__ == "__main__":
    main()
