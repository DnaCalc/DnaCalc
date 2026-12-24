"""Write a wheel of the package with a C library in it, with nothing but Python: a wheel is a zip file with a list.

    python3 wheel.py <version> <platform tag> <library> <folder for the wheel> <file for dist-info/licenses> ...
"""
import base64, hashlib, pathlib, sys, zipfile

version, tag, library, out, *licences = sys.argv[1:]
here = pathlib.Path(__file__).parent
info = f"dnacalc-{version}.dist-info"
readme = (here.parents[2] / "docs/guide/libraries/python.md").read_text(encoding="utf-8")
metadata = f"""Metadata-Version: 2.4
Name: dnacalc
Version: {version}
Summary: Excel's functions, formulas and workbooks in Python, without Excel.
License-Expression: MIT
License-File: LICENSE
License-File: THIRD-PARTY-NOTICES.txt
Author: DNA Kode, Inc.
Project-URL: Homepage, https://dnacalc.com
Project-URL: Source, https://github.com/DnaCalc/DnaCalc
Project-URL: Documentation, https://github.com/DnaCalc/DnaCalc/tree/master/docs/guide/libraries
Keywords: excel,spreadsheet,formula,xlsx
Classifier: Development Status :: 3 - Alpha
Classifier: Programming Language :: Python :: 3
Requires-Python: >=3.10
Description-Content-Type: text/markdown

{readme}"""

files = {f"dnacalc/{one.name}": one for one in sorted((here / "dnacalc").iterdir()) if one.suffix in (".py", ".pyi", ".typed")}
files[f"dnacalc/{pathlib.Path(library).name}"] = pathlib.Path(library)
for one in map(pathlib.Path, licences):
    files[f"{info}/licenses/{one.name}"] = one
held = {name: path.read_bytes() for name, path in files.items()}
held[f"{info}/METADATA"] = metadata.encode()
held[f"{info}/WHEEL"] = f"Wheel-Version: 1.0\nGenerator: dnacalc\nRoot-Is-Purelib: false\nTag: py3-none-{tag}\n".encode()
record = "".join(f"{name},sha256={base64.urlsafe_b64encode(hashlib.sha256(data).digest()).decode().rstrip('=')},{len(data)}\n"
                 for name, data in held.items())
held[f"{info}/RECORD"] = (record + f"{info}/RECORD,,\n").encode()

made = pathlib.Path(out) / f"dnacalc-{version}-py3-none-{tag}.whl"
with zipfile.ZipFile(made, "w", zipfile.ZIP_DEFLATED) as wheel:
    for name, data in held.items():
        entry = zipfile.ZipInfo(name)  # with no time of its own, so that the same files make the same wheel
        entry.compress_type, entry.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
        wheel.writestr(entry, data)
print(made)
