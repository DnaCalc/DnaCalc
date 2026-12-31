"""In an empty directory pass the DnaCalc checkout as the argument."""
import pathlib
import sys
import subprocess
import zipfile
from xml.etree import ElementTree as ET

root = pathlib.Path(sys.argv[1]) / "crates/calc-doc/tests/fixtures/d1/oxdoc/w010-rich-error-cell-edit/parts"
with zipfile.ZipFile("book.xlsx", "w", zipfile.ZIP_DEFLATED) as archive:
    for path in root.rglob("*"):
        if path.is_file():
            archive.write(path, path.relative_to(root))

subprocess.run(["dnacalc", "recalc", "book.xlsx", "--out", "control.xlsx"], check=True)
subprocess.run(["dnacalc", "set", "book.xlsx", "H10", "12", "--out", "new.xlsx"], check=True)

for filename in ["book.xlsx", "control.xlsx", "new.xlsx"]:
    print(filename)
    with zipfile.ZipFile(filename) as archive:
        def xml(name):
            return ET.fromstring(archive.read("xl/" + name + ".xml"))

        metadata = xml("metadata")
        indexes = metadata.find("{*}valueMetadata")
        pointers = metadata.find("{*}futureMetadata")
        assert pointers.get("name") == "XLRICHVALUE"
        records = xml("richData/rdrichvalue")
        structures = xml("richData/rdrichvaluestructure")
        for cell in xml("worksheets/sheet1").iterfind(".//{*}c"):
            if cell.get("r") not in ["B1", "C1", "D1", "E1"]:
                continue
            print(cell.get("r"), cell.findtext("{*}f"), end=" ")
            if "vm" not in cell.attrib:
                print("no detail", cell.findtext("{*}v"))
                continue
            entry = indexes[int(cell.get("vm")) - 1][0]
            pointer = pointers[int(entry.get("v"))].find(".//{*}rvb")
            record = records[int(pointer.get("i"))]
            fields = structures[int(record.get("s"))]
            print({key.get("n"): item.text for key, item in zip(fields, record)})
