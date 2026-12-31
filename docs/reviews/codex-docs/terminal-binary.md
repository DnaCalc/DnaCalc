# The terminal lets you edit an XLSB workbook before telling you it cannot save it in place

**Dead end for binary workbook edits.** Omarchy v0.3.0 tarball and linux-v0.3.0 CLI at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide at `0354694cb47f90a30077b521e7c3ef08512fc721`. Tested the packaged terminal program on Linux x64.

1. In a fresh folder unpack `dna-calc-omarchy-0.3.0-linux-x64.tar.gz` and put its bin directory on PATH. Copy the clone's `crates/calc-doc/tests/fixtures/dc_5sr/features.xlsb` to `book.xlsb`.
2. Run `dnacalc tui book.xlsb`. On Data, type 1250 into A1 and press Enter. Press Ctrl+S.
3. Read the status line. On this disposable copy, press Ctrl+Q, choose Don't save and check `dnacalc get book.xlsb A1`.
4. In the same terminal use `dnacalc set book.xlsb A1 1250 --out new.xlsb`, then `dnacalc get new.xlsb A1 D1 --json`.

**Observed** — The workbook opens with all three tabs. Ctrl+S says “DNA Calc saves .xlsx, .xlsm, .xltx, .xltm and .xlam files.” The edit remains unsaved. Quit asks before discarding it. The original still holds 1. The same executable's set command succeeds on this file, recalculating 24 formulas. The binary copy holds 1250 and 12500.

**Expected** — The shipped README offers “the same workbooks in a terminal”. The Omarchy guide opens with XLSB support, then names chart and macro limits for the terminal. It needs to flag the save restriction before people start entering data. The set command can save this particular edit to a binary copy. The file itself and the binary writer both handled it.

**Reproduction** — 2/2 fresh copies and terminal sessions with the Omarchy executable. The separate Linux release has a byte-identical runner. The graphical application and an actual Omarchy desktop were not checked.
