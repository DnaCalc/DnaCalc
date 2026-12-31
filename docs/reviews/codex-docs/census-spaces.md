# A space in a workbook name leaves both its macros out of the portability report

**Dead end for the affected file.** Linux x64, Python 3.14.4 with olefile, `tools/corpus-vba-census/README.md` and scripts at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh folder copy footprint.py and footprint_report.py from `tools/corpus-vba-census`. Make a subfolder named books. Copy `apps/dnacalc/tests/fixtures/userforms/sheet-buttons.xlsm` there as `Sheet Buttons.xlsm`.
2. Make paths.txt with the single line `Sheet Buttons.xlsm`. Follow “Host-reach footprint” with `python3 -I footprint.py --list paths.txt --root books --out scan`.
3. Run `python3 -I footprint_report.py --clean scan --out docs/design/portable-execution`. Inspect scan/procedures.jsonl and the procedures rows of static-class-clean.tsv in the output directory.
4. Repeat in a clean directory with a hyphen replacing the space in the file name and list. Keep the workbook bytes unchanged.

**Observed** — Both commands exit 0. The first command reports two FileNotFoundError entries and zero projects for one existing workbook. The records identify “Sheet” and “Buttons” separately. The second command writes zero counts for every procedure class on every platform. The control reads one project with two procedures, one classified native and one host on Linux.

**Expected** — The same file should contribute the same two procedures. The README leaves the list format unspecified. The reader needs to know that any whitespace splits paths, even inside a filename, and to use space-free relative paths and check scan-summary.json for unreadable files before accepting the report. This concerns the offline measurement scripts. No macro was run.

**Reproduction** — 2/2 fresh folders with both spellings and separate output folders. Each hyphenated control passed.
