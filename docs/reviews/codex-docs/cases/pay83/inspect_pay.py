"""Report the strike marks actually used by each cell in these one-sheet workbooks."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET

def payments(path):
    with ZipFile(path) as z:
        strings = ET.fromstring(z.read("xl/sharedStrings.xml"))
        sheet = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
    for cell in sheet.iterfind(".//{*}c"):
        if cell.get("t") == "s":
            label = strings[int(cell.findtext("{*}v"))]
        elif cell.get("t") == "inlineStr":
            label = cell.find("{*}is")
        else:
            continue
        if "".join(label.itertext()) == "North / South":
            crossed = [run.findtext("{*}t") for run in label.findall("{*}r")
                       if run.find(".//{*}strike") is not None]
            yield cell.get("r"), crossed

if __name__ == "__main__":
    for path in sys.argv[1:]:
        print(path, list(payments(path)))
