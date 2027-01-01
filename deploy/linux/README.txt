dnacalc @VERSION@: the DNA Calc runner for Linux (x86-64, glibc 2.31 or later)

Open an Excel workbook, recalculate it with the DNA Calc engine, and compare, read, edit or save.

  dnacalc diff   book.xlsx             recalculate; compare every formula cell with the file's cached values
  dnacalc recalc book.xlsx --out new.xlsx
  dnacalc get    book.xlsx Sheet1!A1 B2
  dnacalc set    book.xlsx A1 "=1+2" --out new.xlsx
  dnacalc run    book.xlsm --macro Module1.MyFunction --arg 4 --macro-level guarded
  dnacalc serve                       open the printed URL in Firefox or Chromium; Ctrl+C stops it
  dnacalc --help | --version

At a prompt, put an address with a sheet's name in single quotes ('Sheet1!A1'), because the shell has a
meaning of its own for the exclamation mark.

Add --json for one JSON document on stdout (not for serve). The macros in a workbook run
only when you allow them: with --macro-level guarded they can work on the workbook but cannot reach
your files or other programs, and with --macro-level unguarded they can do anything you can. Without
the option macro security is Off and no macro runs. https://dnacalc.com/help/macros/
Exit status: 0 done (diff: all cells matched), 1 done with differing or refused cells, 2 wrong usage
or something dnacalc cannot do. A formula that DNA Calc cannot calculate is refused, which means that
it says what is missing and gives no value. diff counts it as a failure.

serve carries the workbook page inside the executable. Its WebSocket uses the native workbook
worker. Open and save use your browser's file picker and downloads. It binds only to 127.0.0.1,
chooses a free port and a fresh private URL each run; keep that URL private. --port N selects a
port. Macros do not run until you allow them in the page.
Add-ins written in VBA load as they are. .xll files and COM add-ins are Windows programs: those made
with .NET (Excel-DNA) can be tried with --windows-compatibility, and the others do not load.
https://dnacalc.com/help/add-ins/
--addin FILE loads one: also an Office Add-in, or an XLL add-in that was built again for Linux.
The guide: https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/LINUX.md
Install: unpack the tarball and copy `dnacalc` anywhere on PATH, or install the .deb
(`sudo apt install ./dnacalc_@VERSION@_amd64.deb`).

LICENSE is the MIT licence of DNA Calc. THIRD-PARTY-NOTICES.txt lists the notices of ported
code and the crates linked in. https://dnacalc.com
