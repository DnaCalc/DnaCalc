# The library guide promises a build check for VBA examples that it skips

**Confusion for someone verifying a VBA installation.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Repository guides and task at `09ef964092a49686e6350d52587d5b7d400c2697`.

1. In a fresh folder unpack the Linux x64 archive with `tar xzf dnacalc-libraries-*-linux-x64.tar.gz` and enter it with `cd dnacalc-libraries-*-linux-x64/`.
2. Open guide/README.md. Follow its VBA row. Compare “For an agent or a script” and “Build and check” with the last paragraph of guide/vba.md.
3. In the clone compare the same two pages under `docs/guide/libraries`. Check the guide pages selected by `tools/xtask/src/libraries.rs` by searching for `"c.md"`, `"python.md"`, `"csharp.md"`, `"powershell.md"`, `"javascript.md"` and `"vba.md"`.

**Observed** — The overview says that `cargo xtask libraries` runs every example and compares its output. The VBA guide says the task runs neither of its examples. Neither has an expected-output block. The task copies DnaCalc.bas and the pages into the package. It selects the other five languages for guide checks. The separate Windows loan.vbs sample does not check the VBA page.

**Expected** — Tell readers at the point where they choose the build check that VBA needs separate verification. The VBA page describes earlier manual trials. A successful package check alone cannot confirm that Declare finds the shared library or that the workbook saves where expected.

**Reproduction** — 2/2 fresh extractions, also present in the clone. Checked the task's page selection by inspection. No full cross-platform build or Windows COM test. The Linux Declare example itself [ran successfully](vba-output.md).
