# A shared Office add-in ZIP cannot be used with dnacalc --addin

**Dead end for someone given the archive.** Linux x64 CLI `linux-v0.3.0`, build `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide and sample at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Put the release CLI on PATH. In an empty folder copy the five files from `docs/guide/linux/first-addin` and an ordinary workbook as `book.xlsx`. I used the loan.xlsx saved in the Python guide.
2. Make the ZIP from §4 of `docs/guide/LINUX.md`, with all files at its root. I used `python3 -m zipfile -c first-addin.zip manifest.xml functions.json functions.js pane.html icon.png` because the zip program was unavailable. Check with `unzip -t first-addin.zip`.
3. Run `dnacalc set book.xlsx C1 '=FIRST.GROSS(100)' --addin first-addin.zip --macro-level guarded --out out.xlsx --json`.
4. Repeat with `--addin manifest.xml` in place of the ZIP.

**Observed** — The archive passes its integrity check. Step 3 exits 2 with “expected an Office manifest (.xml or .json) or script (.js or .mjs)”. Step 4 exits 0, calculates approximately 115 and saves out.xlsx.

**Expected** — Section 4 lists ZIP and manifest.xml together and says “`dnacalc` takes the same files with `--addin`”. The command should accept the shared archive under that description. Readers using the release need to know to unpack it and pass the manifest, keeping the other files alongside. I did not test desktop loading.

**Reproduction** — 2/2 fresh directories, archives and CLI sessions.
