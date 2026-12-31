# The Linux CLI rejects the guide's localhost form of an Office add-in manifest

**Dead end for a reader reusing an Excel manifest.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guide and sample at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In a fresh folder put the five files from `docs/guide/linux/first-addin`, [standard.xlsx](cases/standard.xlsx) renamed book.xlsx and [local.xml](cases/local.xml). Put the released CLI on PATH.
2. Compare local.xml with manifest.xml. The only change is the prefix `https://localhost:3000/` on the five references to the script, metadata, picture and pane. All those files are next to both manifests. Leave the web server off.
3. Run `dnacalc set book.xlsx B1 '=FIRST.GROSS(100)' --addin local.xml --macro-level guarded --out result.xlsx --json`.
4. Repeat with `--addin manifest.xml`. Run `dnacalc diff result.xlsx --addin manifest.xml --macro-level guarded`.

**Observed** — Step 3 exits 2 and produces no file. It asks for a path relative to the add-in and names `https://localhost:3000/functions.js`. Step 4 exits 0, saves approximately 115 in B1 and matches the one formula.

**Expected** — Section 4 of `docs/guide/LINUX.md` says the CLI takes the same files and that this exact form of web address resolves to a file beside the manifest. The CLI help specifies relative names. Readers using this release need that distinction in the guide. Use local filenames for script and metadata in the CLI manifest. This occurs with an unpacked XML file, independent of ZIP support. Desktop and browser loading were not checked.

**Reproduction** — 2/2 fresh folders, each with new copies of the five sample files, a newly generated XML variant and separate CLI processes for both forms.
