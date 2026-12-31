from zipfile import ZipFile, ZIP_DEFLATED
from pathlib import Path
import sys

fixtures = Path(sys.argv[1]) / "crates/calc-host/tests/fixtures"
for folder, sheet, number in [("pivot_getpivotdata", 17, "7162.75"), ("pivot_cube", 1, "42.3")]:
    source = fixtures / folder / "oracle.xlsx"
    with ZipFile(source) as original, ZipFile(folder + ".xlsx", "w", ZIP_DEFLATED) as copy:
        for member in original.namelist():
            data = original.read(member)
            if member == f"xl/worksheets/sheet{sheet}.xml":
                old = f"</f><v>{number}</v>".encode()
                assert old in data
                data = data.replace(old, b"</f><v>1</v>", 1)
            copy.writestr(member, data)
